//! About: the signed-in server's version and build next to Matty's, as
//! the official client's "About Mattermost" shows them, with a button that
//! copies them for a bug report.

use gpui_kit::{
    Context, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Window, div,
};

use crate::style::{self, TypeStyleExt as _};
use crate::t;
use crate::ui::{
    button::{Button, ButtonVariant},
    dialog::{DialogHandle, dialog_description, dialog_title},
    theme::UiTheme,
};

gpui_kit::actions!(
    matty,
    [
        /// Show the signed-in server's version and build. (MM)
        ShowAbout,
    ]
);

/// What the signed-in server says about its build.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerAbout {
    /// The site name the admin set, such as "Mattermost".
    pub site: SharedString,
    pub server: SharedString,
    pub version: SharedString,
    pub enterprise: bool,
    pub build_number: Option<SharedString>,
    pub build_date: Option<SharedString>,
    pub build_hash: Option<SharedString>,
    /// The license tier, such as `professional`, when licensed.
    pub plan: Option<SharedString>,
    /// Who the license is for.
    pub licensed_to: Option<SharedString>,
}

impl gpui_kit::Global for ServerAbout {}

impl ServerAbout {
    pub fn of(server: &str, capabilities: &matty_api::ServerCapabilities) -> Self {
        let text = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|value| SharedString::from(value.to_owned()))
        };
        Self {
            site: text(&capabilities.site_name).unwrap_or_else(|| "Mattermost".into()), // i18n-ignore: the product name
            server: server.trim_end_matches('/').to_owned().into(),
            version: capabilities.version.to_string().into(),
            enterprise: capabilities.enterprise_ready,
            build_number: text(&capabilities.build_number),
            build_date: text(&capabilities.build_date),
            build_hash: text(&capabilities.build_hash),
            plan: text(&capabilities.sku),
            licensed_to: text(&capabilities.licensed_to),
        }
    }

    /// Label and value pairs, in the order the dialog lists them.
    fn rows(&self) -> Vec<(SharedString, SharedString)> {
        let mut rows = vec![
            (t!("about-server"), self.server.clone()),
            (t!("about-version"), self.version.clone()),
            (
                t!("about-edition"),
                if self.enterprise {
                    t!("about-edition-enterprise")
                } else {
                    t!("about-edition-team")
                },
            ),
        ];
        if let Some(plan) = &self.plan {
            rows.push((t!("about-plan"), plan_name(plan)));
        }
        if let Some(company) = &self.licensed_to {
            rows.push((t!("about-licensed-to"), company.clone()));
        }
        for (label, value) in [
            (t!("about-build-number"), &self.build_number),
            (t!("about-build-date"), &self.build_date),
            (t!("about-build-hash"), &self.build_hash),
        ] {
            if let Some(value) = value {
                rows.push((label, value.clone()));
            }
        }
        rows.push((t!("about-matty"), crate::VERSION.into()));
        rows
    }

    /// The rows as plain text, one per line, for a bug report.
    pub fn details(&self) -> String {
        self.rows()
            .into_iter()
            .map(|(label, value)| format!("{label}: {value}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// A license tier as Mattermost names it to people.
fn plan_name(sku: &str) -> SharedString {
    match sku {
        "starter" => "Starter".into(),              // i18n-ignore: plan name
        "professional" => "Professional".into(),    // i18n-ignore: plan name
        "enterprise" => "Enterprise".into(),        // i18n-ignore: plan name
        "advanced" => "Enterprise Advanced".into(), // i18n-ignore: plan name
        "entry" => "Entry".into(),                  // i18n-ignore: plan name
        other => other.to_owned().into(),
    }
}

pub struct AboutView {
    handle: DialogHandle,
    copied: bool,
}

impl Default for AboutView {
    fn default() -> Self {
        Self::new()
    }
}

impl AboutView {
    pub fn new() -> Self {
        Self {
            handle: DialogHandle::new(false),
            copied: false,
        }
    }

    pub fn handle(&self) -> &DialogHandle {
        &self.handle
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.copied = false;
        self.handle.open(window, cx);
        cx.notify();
    }
}

impl Render for AboutView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let about = cx.try_global::<ServerAbout>().cloned().unwrap_or_default();
        let details = about.details();
        let label_width = theme.space(32.);
        div()
            .flex()
            .flex_col()
            .gap(theme.space(4.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.space(1.))
                    .child(
                        dialog_title("about.title", cx)
                            .child(t!("about-title", site = about.site.to_string())),
                    )
                    .child(dialog_description("about.description", cx).child(t!("about-detail"))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.space(2.))
                    .type_style(style::UI, &theme)
                    .children(about.rows().into_iter().map(|(label, value)| {
                        div()
                            .flex()
                            .gap(theme.space(3.))
                            .child(
                                div()
                                    .w(label_width)
                                    .flex_none()
                                    .text_color(theme.colors.muted_foreground)
                                    .child(label),
                            )
                            .child(div().flex_1().min_w_0().child(value))
                    })),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(theme.space(2.))
                    .child(
                        Button::new("about.copy")
                            .variant(ButtonVariant::Outline)
                            .label(if self.copied {
                                t!("about-copied")
                            } else {
                                t!("about-copy")
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                    details.clone(),
                                ));
                                this.copied = true;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("about.close")
                            .variant(ButtonVariant::Default)
                            .label(t!("about-close"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.handle.close(window, cx);
                            })),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_read_like_the_dialog() {
        let about = ServerAbout {
            site: "Mattermost".into(),
            server: "https://chat.example.com".into(),
            version: "10.5.14".into(),
            enterprise: true,
            build_number: Some("1234".into()),
            build_date: None,
            build_hash: Some("0a4b2d5".into()),
            plan: None,
            licensed_to: None,
        };
        assert_eq!(
            about.details(),
            format!(
                "Server: https://chat.example.com\nMattermost version: 10.5.14\n\
                 Edition: Enterprise Edition\nBuild number: 1234\nBuild hash: 0a4b2d5\n\
                 Matty: {}",
                crate::VERSION
            )
        );
        let licensed = ServerAbout {
            plan: Some("advanced".into()),
            licensed_to: Some("Example Inc.".into()),
            ..about
        };
        assert!(licensed.details().contains(
            "Edition: Enterprise Edition\nPlan: Enterprise Advanced\nLicensed to: Example Inc.\n"
        ));
    }
}
