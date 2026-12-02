//! Sign-in, sessions and the current user (PLAN §6.3 "Login details", §6.6).

use reqwest::Method;
use serde::Serialize;
use serde_json::Value;

use crate::{
    ApiError, Client,
    models::{ProfileField, Session, TermsOfService, User, UserTermsOfService},
};

/// The error id Mattermost uses when an MFA code is required or wrong. Matty
/// detects MFA by this id, not by the HTTP status.
pub const MFA_REQUIRED_ID: &str = "mfa.validate_token.authenticate.app_error";

/// The error id Mattermost uses when the MFA code was checked and is wrong.
/// It also maps to [`ApiError::MfaRequired`]: the caller knows whether it
/// sent a code.
pub const MFA_BAD_CODE_ID: &str = "api.user.check_user_mfa.bad_code.app_error";

/// What to sign in with.
#[derive(Clone, Default)]
pub struct Credentials {
    /// Email or username.
    pub login_id: String,
    /// Password.
    pub password: String,
    /// The MFA code, once the server has asked for one.
    pub mfa_token: Option<String>,
    /// Sign in against AD/LDAP only.
    pub ldap_only: bool,
    /// A push-notification device, `<platform>:<token>` such as
    /// `apple:…` or `android_rn:…`. Leave it empty on desktop: servers from
    /// 12.0 refuse the sign-in when it is anything else.
    pub device_id: String,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("login_id", &self.login_id)
            .field("password", &"[redacted]")
            .field("mfa_token", &self.mfa_token.as_ref().map(|_| "[redacted]"))
            .field("ldap_only", &self.ldap_only)
            .field("device_id", &self.device_id)
            .finish()
    }
}

#[derive(Serialize)]
struct LoginBody<'a> {
    login_id: &'a str,
    password: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    token: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    device_id: &'a str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    ldap_only: bool,
}

/// A successful sign-in: a client that carries the new session, and the user.
#[derive(Debug)]
pub struct SignedIn {
    /// The same server, now with the session token.
    pub client: Client,
    /// The signed-in user.
    pub user: User,
}

impl Client {
    /// `POST users/login`. The session token comes back in the `Token` header.
    /// Returns [`ApiError::MfaRequired`] when the account needs an MFA code
    /// (call again with `mfa_token` set).
    pub async fn login(&self, credentials: &Credentials) -> Result<SignedIn, ApiError> {
        let body = LoginBody {
            login_id: &credentials.login_id,
            password: &credentials.password,
            token: credentials.mfa_token.as_deref().unwrap_or(""),
            device_id: &credentials.device_id,
            ldap_only: credentials.ldap_only,
        };
        let body = serde_json::to_vec(&body).map_err(|e| ApiError::Decode(e.to_string()))?;
        self.sign_in("users/login", body).await
    }

    /// `POST users/login/desktop_token`: finishes SSO with the short-lived
    /// `server_token` from the `mattermost://` hand-off (PLAN §6.6).
    pub async fn login_desktop_token(
        &self,
        server_token: &str,
        device_id: &str,
    ) -> Result<SignedIn, ApiError> {
        let body = serde_json::json!({ "token": server_token, "device_id": device_id });
        self.sign_in("users/login/desktop_token", body.to_string().into_bytes())
            .await
    }

    /// Signs in with a personal access token: `with_token` plus `users/me`.
    pub async fn login_personal_access_token(&self, token: &str) -> Result<SignedIn, ApiError> {
        let client = self.with_token(token);
        let user = client.me().await?;
        Ok(SignedIn { client, user })
    }

    async fn sign_in(&self, path: &str, body: Vec<u8>) -> Result<SignedIn, ApiError> {
        let response = self
            .send(Method::POST, path, &[], Some(body))
            .await
            .map_err(mfa)?;
        let token = response
            .headers()
            .get("token")
            .and_then(|value| value.to_str().ok())
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .ok_or_else(|| ApiError::Decode("the server did not return a session token".into()))?;
        let bytes = response.bytes().await.map_err(ApiError::from_transport)?;
        let user: User =
            serde_json::from_slice(&bytes).map_err(|e| ApiError::Decode(e.to_string()))?;
        Ok(SignedIn {
            client: self.with_token(token),
            user,
        })
    }

    /// `POST users/logout`: ends this client's session on the server.
    pub async fn logout(&self) -> Result<(), ApiError> {
        self.post::<_, Value>("users/logout", &serde_json::json!({}))
            .await
            .map(|_| ())
    }

    /// `GET users/me`.
    pub async fn me(&self) -> Result<User, ApiError> {
        self.get("users/me").await
    }

    /// `POST users/{user_id}/image`: sets the user's profile picture from
    /// an image file (JPEG, PNG, GIF or BMP).
    pub async fn set_profile_image(
        &self,
        user_id: &str,
        bytes: Vec<u8>,
        file_name: String,
    ) -> Result<(), ApiError> {
        let part = reqwest::multipart::Part::bytes(bytes).file_name(file_name);
        let form = reqwest::multipart::Form::new().part("image", part);
        self.send_multipart(&format!("users/{user_id}/image"), form)
            .await
            .map(|_| ())
    }

    /// `DELETE users/{user_id}/image`: goes back to the generated picture.
    pub async fn reset_profile_image(&self, user_id: &str) -> Result<(), ApiError> {
        self.delete::<Value>(&format!("users/{user_id}/image"))
            .await
            .map(|_| ())
    }

    /// `GET users/{user_id}/sessions`.
    pub async fn sessions(&self, user_id: &str) -> Result<Vec<Session>, ApiError> {
        self.get(&format!("users/{user_id}/sessions")).await
    }

    /// `PUT users/{user_id}/active`: deactivates the account with
    /// `false`, which also ends its sessions.
    pub async fn set_user_active(&self, user_id: &str, active: bool) -> Result<(), ApiError> {
        self.put::<_, Value>(
            &format!("users/{user_id}/active"),
            &serde_json::json!({ "active": active }),
        )
        .await
        .map(|_| ())
    }

    /// `PUT users/{user_id}/password`.
    pub async fn change_password(
        &self,
        user_id: &str,
        current: &str,
        new: &str,
    ) -> Result<(), ApiError> {
        self.put::<_, Value>(
            &format!("users/{user_id}/password"),
            &serde_json::json!({ "current_password": current, "new_password": new }),
        )
        .await
        .map(|_| ())
    }

    /// `POST users/{user_id}/mfa/generate`: a new secret for an
    /// authenticator app, which counts once [`Self::set_mfa`] confirms it.
    pub async fn generate_mfa_secret(&self, user_id: &str) -> Result<MfaSecret, ApiError> {
        self.post(
            &format!("users/{user_id}/mfa/generate"),
            &serde_json::json!({}),
        )
        .await
    }

    /// `PUT users/{user_id}/mfa`: turns multi-factor authentication on
    /// with a `code` from the app, or off.
    pub async fn set_mfa(&self, user_id: &str, activate: bool, code: &str) -> Result<(), ApiError> {
        self.put::<_, Value>(
            &format!("users/{user_id}/mfa"),
            &serde_json::json!({ "activate": activate, "code": code }),
        )
        .await
        .map(|_| ())
    }

    /// `GET users/{user_id}/tokens`: the user's personal access tokens,
    /// without their secrets.
    pub async fn access_tokens(&self, user_id: &str) -> Result<Vec<AccessToken>, ApiError> {
        self.get(&format!("users/{user_id}/tokens?page=0&per_page=200"))
            .await
    }

    /// `POST users/{user_id}/tokens`: a new personal access token. The
    /// answer is the only time the server shows its secret.
    pub async fn create_access_token(
        &self,
        user_id: &str,
        description: &str,
    ) -> Result<AccessToken, ApiError> {
        self.post(
            &format!("users/{user_id}/tokens"),
            &serde_json::json!({ "description": description }),
        )
        .await
    }

    /// `POST users/tokens/enable` or `users/tokens/disable`.
    pub async fn set_access_token_active(
        &self,
        token_id: &str,
        active: bool,
    ) -> Result<(), ApiError> {
        let path = if active {
            "users/tokens/enable"
        } else {
            "users/tokens/disable"
        };
        self.post::<_, Value>(path, &serde_json::json!({ "token_id": token_id }))
            .await
            .map(|_| ())
    }

    /// `POST users/tokens/revoke`: deletes a personal access token.
    pub async fn revoke_access_token(&self, token_id: &str) -> Result<(), ApiError> {
        self.post::<_, Value>(
            "users/tokens/revoke",
            &serde_json::json!({ "token_id": token_id }),
        )
        .await
        .map(|_| ())
    }

    /// `GET terms_of_service`: the server's custom terms of service.
    pub async fn terms_of_service(&self) -> Result<TermsOfService, ApiError> {
        self.get("terms_of_service").await
    }

    /// `GET users/{user_id}/terms_of_service`: the terms the user last
    /// accepted; `None` when they never accepted any (404).
    pub async fn user_terms_of_service(
        &self,
        user_id: &str,
    ) -> Result<Option<UserTermsOfService>, ApiError> {
        match self.get(&format!("users/{user_id}/terms_of_service")).await {
            Ok(accepted) => Ok(Some(accepted)),
            Err(error) if error.is_not_found() => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// `GET custom_profile_attributes/fields`: the profile attributes an
    /// admin defined (Enterprise).
    pub async fn profile_fields(&self) -> Result<Vec<ProfileField>, ApiError> {
        self.get("custom_profile_attributes/fields").await
    }

    /// `GET users/{user_id}/custom_profile_attributes`: a user's profile
    /// attribute values by field id: text, an option id, or a list of them.
    pub async fn profile_values(
        &self,
        user_id: &str,
    ) -> Result<std::collections::HashMap<String, Value>, ApiError> {
        self.get(&format!("users/{user_id}/custom_profile_attributes"))
            .await
    }

    /// `POST users/{user_id}/terms_of_service`: accepts or declines the
    /// terms `terms_id`.
    pub async fn answer_terms_of_service(
        &self,
        user_id: &str,
        terms_id: &str,
        accepted: bool,
    ) -> Result<(), ApiError> {
        self.post::<_, Value>(
            &format!("users/{user_id}/terms_of_service"),
            &serde_json::json!({ "serviceTermsId": terms_id, "accepted": accepted }),
        )
        .await
        .map(|_| ())
    }

    /// `GET users/{user_id}/oauth/apps/authorized`: the OAuth 2.0 apps the
    /// user let act for them.
    pub async fn authorized_oauth_apps(
        &self,
        user_id: &str,
    ) -> Result<Vec<crate::models::OAuthApp>, ApiError> {
        let apps: Option<Vec<_>> = self
            .get(&format!("users/{user_id}/oauth/apps/authorized"))
            .await?;
        Ok(apps.unwrap_or_default())
    }

    /// `POST /oauth/deauthorize` (at the server's root, not API v4): takes
    /// back the user's permission for an OAuth 2.0 app, which also ends
    /// its access tokens.
    pub async fn deauthorize_oauth_app(&self, client_id: &str) -> Result<(), ApiError> {
        self.root_json::<_, Value>(
            Method::POST,
            "oauth/deauthorize",
            Some(&serde_json::json!({ "client_id": client_id })),
        )
        .await
        .map(|_| ())
    }

    /// `POST users/{user_id}/sessions/revoke`.
    pub async fn revoke_session(&self, user_id: &str, session_id: &str) -> Result<(), ApiError> {
        self.post::<_, Value>(
            &format!("users/{user_id}/sessions/revoke"),
            &serde_json::json!({ "session_id": session_id }),
        )
        .await
        .map(|_| ())
    }
}

/// A personal access token, from `users/{user_id}/tokens`.
#[derive(Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default)]
pub struct AccessToken {
    /// The token's id, which is not a secret.
    pub id: String,
    /// The secret itself: only in the answer that created it.
    pub token: String,
    /// Whose it is.
    pub user_id: String,
    /// What it is for, in the owner's words.
    pub description: String,
    /// Off tokens stay listed but sign nothing in.
    pub is_active: bool,
}

impl std::fmt::Debug for AccessToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccessToken")
            .field("id", &self.id)
            .field("description", &self.description)
            .field("is_active", &self.is_active)
            .finish_non_exhaustive()
    }
}

/// A new multi-factor secret, from `POST users/{user_id}/mfa/generate`.
#[derive(Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default)]
pub struct MfaSecret {
    /// The secret, in base32, for typing into an authenticator app.
    pub secret: String,
    /// The same secret as a QR code: a base64 PNG.
    pub qr_code: String,
}

impl std::fmt::Debug for MfaSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MfaSecret").finish_non_exhaustive()
    }
}

fn mfa(error: ApiError) -> ApiError {
    if matches!(error.id(), Some(MFA_REQUIRED_ID | MFA_BAD_CODE_ID)) {
        ApiError::MfaRequired
    } else {
        error
    }
}
