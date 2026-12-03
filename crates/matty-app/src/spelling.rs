//! Spell checking in the composers (#224): misspelled words get gpuicn's
//! wavy underline a moment after typing stops, and right-clicking one
//! offers the checker's suggestions, "Add to Dictionary", which Matty
//! remembers, and "Ignore Spelling", until Matty quits.
//!
//! The checker is `matty-spell`'s: the platform's on macOS, the Hunspell
//! dictionary for the user's language on Linux. Without one, nothing is
//! underlined.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui_kit::{App, Entity, SharedString, Task, WeakEntity};
use matty_spell::Speller;

use crate::settings::SettingsStore;
use crate::t;
use crate::ui::composer::ComposerState;
use crate::ui::input::InputEvent;

/// How long typing has to pause before the draft is checked.
const PAUSE: Duration = Duration::from_millis(250);

/// How many suggestions the menu offers.
const SUGGESTIONS: usize = 5;

/// Stops underlining a word until Matty quits.
#[derive(Clone, PartialEq, Debug, gpui_kit::Action)]
#[action(namespace = matty, no_json)]
pub struct IgnoreSpelling {
    pub word: SharedString,
}

/// Never underlines `word` again, as the desktop app's "Add to
/// Dictionary" does; the settings keep it.
#[derive(Clone, PartialEq, Debug, gpui_kit::Action)]
#[action(namespace = matty, no_json)]
pub struct AddToDictionary {
    pub word: SharedString,
}

/// The checker, loaded on the first check, and the composers it watches.
#[derive(Default)]
struct Spelling {
    /// `None` until loaded; then `None` inside when there is no checker.
    speller: Option<Option<Rc<RefCell<Speller>>>>,
    composers: Vec<WeakEntity<ComposerState>>,
}

impl gpui_kit::Global for Spelling {}

/// The checker, loading it the first time.
fn speller(cx: &mut App) -> Option<Rc<RefCell<Speller>>> {
    let loaded = cx
        .try_global::<Spelling>()
        .is_some_and(|spelling| spelling.speller.is_some());
    if !loaded {
        let (added, language) = SettingsStore::try_global(cx)
            .map(|store| {
                let settings = store.read(cx).get();
                (
                    settings.dictionary.clone(),
                    settings.spelling_language.clone(),
                )
            })
            .unwrap_or_default();
        let mut speller = match language {
            Some(language) => Speller::for_language(&language),
            None => Speller::system(),
        };
        match &mut speller {
            Some(speller) => {
                for word in &added {
                    speller.ignore(word);
                }
            }
            None => tracing::info!("no spell checker for this language; drafts are not checked"),
        }
        cx.default_global::<Spelling>().speller =
            Some(speller.map(|speller| Rc::new(RefCell::new(speller))));
    }
    let spelling = cx.default_global::<Spelling>();
    spelling.speller.clone().flatten()
}

/// Checks `composer`'s draft as the user types.
pub(crate) fn check(composer: &Entity<ComposerState>, cx: &mut App) {
    let spelling = cx.default_global::<Spelling>();
    spelling
        .composers
        .retain(|composer| composer.upgrade().is_some());
    spelling.composers.push(composer.downgrade());
    if !cx.has_global::<IgnoreRegistered>() {
        cx.set_global(IgnoreRegistered);
        cx.on_action(|action: &IgnoreSpelling, cx| ignore(&action.word, cx));
        cx.on_action(|action: &AddToDictionary, cx| add_to_dictionary(&action.word, cx));
        // Turning checking off clears the underlines; on, checks again.
        // Another language loads its dictionary and checks again.
        if let Some(store) = SettingsStore::try_global(cx) {
            let mut was = (enabled(cx), language(cx));
            cx.observe(&store, move |_, cx| {
                let now = (enabled(cx), language(cx));
                if now != was {
                    if now.1 != was.1 {
                        cx.default_global::<Spelling>().speller = None;
                    }
                    was = now;
                    underline_all(cx);
                }
            })
            .detach();
        }
    }

    composer.update(cx, |state, cx| {
        state.set_on_misspelling_menu(
            |menu, _, cx| {
                let Some(speller) = speller(cx) else {
                    return;
                };
                let word = menu.word().clone();
                let suggestions = speller.borrow().suggestions(&word, SUGGESTIONS);
                for suggestion in suggestions {
                    menu.suggestion(suggestion);
                }
                menu.separator();
                menu.item(
                    t!("spelling-add"),
                    Box::new(AddToDictionary { word: word.clone() }),
                );
                menu.item(t!("spelling-ignore"), Box::new(IgnoreSpelling { word }));
            },
            cx,
        );
    });

    let input = composer.read(cx).input().clone();
    let weak = composer.downgrade();
    let pending: Rc<RefCell<Option<Task<()>>>> = Rc::default();
    cx.subscribe(&input, move |_, event: &InputEvent, cx| {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        let weak = weak.clone();
        let task = cx.spawn(async move |cx| {
            cx.background_executor().timer(PAUSE).await;
            cx.update(|cx| {
                if let Some(composer) = weak.upgrade() {
                    underline(&composer, cx);
                }
            });
        });
        // A newer edit restarts the wait.
        pending.replace(Some(task));
    })
    .detach();
}

/// Marker that the ignore action has a handler.
struct IgnoreRegistered;

impl gpui_kit::Global for IgnoreRegistered {}

/// Whether Settings has spell checking on.
fn enabled(cx: &App) -> bool {
    SettingsStore::try_global(cx).is_none_or(|store| store.read(cx).get().check_spelling)
}

/// The dictionary Settings picked, if any.
fn language(cx: &App) -> Option<String> {
    SettingsStore::try_global(cx).and_then(|store| store.read(cx).get().spelling_language.clone())
}

/// The installed dictionaries Settings offers, found once.
pub(crate) fn installed_languages() -> &'static [String] {
    static INSTALLED: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    INSTALLED.get_or_init(matty_spell::installed_languages)
}

/// Underlines the draft's misspelled words, or none with checking off.
fn underline(composer: &Entity<ComposerState>, cx: &mut App) {
    if !enabled(cx) {
        composer.update(cx, |state, cx| state.set_misspellings(Vec::new(), cx));
        return;
    }
    let Some(speller) = speller(cx) else {
        return;
    };
    let text = composer.read(cx).value(cx);
    let ranges = speller.borrow().misspelled(&text);
    composer.update(cx, |state, cx| state.set_misspellings(ranges, cx));
}

/// Checks every open draft again.
fn underline_all(cx: &mut App) {
    let composers: Vec<_> = cx
        .default_global::<Spelling>()
        .composers
        .iter()
        .filter_map(WeakEntity::upgrade)
        .collect();
    for composer in composers {
        underline(&composer, cx);
    }
}

/// Ignores `word` and checks every draft again without it.
fn ignore(word: &str, cx: &mut App) {
    let Some(speller) = speller(cx) else {
        return;
    };
    speller.borrow_mut().ignore(word);
    underline_all(cx);
}

/// Ignores `word` from now on, and keeps it in the settings so it stays
/// ignored after Matty restarts.
fn add_to_dictionary(word: &str, cx: &mut App) {
    if let Some(store) = SettingsStore::try_global(cx) {
        store.update(cx, |store, cx| {
            store.update(cx, |settings| {
                if !settings.dictionary.iter().any(|known| known == word) {
                    settings.dictionary.push(word.to_owned());
                }
            })
        });
    }
    ignore(word, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// matty-spell's test dictionary, so the result does not depend on the
    /// machine's.
    fn use_test_dictionary(cx: &mut App) {
        let speller = Speller::from_hunspell(
            include_str!("../../matty-spell/tests/fixtures/en_test.aff"),
            include_str!("../../matty-spell/tests/fixtures/en_test.dic"),
        )
        .expect("the test dictionary reads");
        cx.default_global::<Spelling>().speller = Some(Some(Rc::new(RefCell::new(speller))));
    }

    #[gpui_kit::test]
    fn drafts_are_underlined_once_typing_pauses(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::settings::SettingsStore::init(None, cx);
            use_test_dictionary(cx);
        });
        let (composer, cx) = cx.add_window_view(|window, cx| ComposerState::new(4, window, cx));
        cx.update(|_, cx| check(&composer, cx));
        let underlined = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|_, cx| {
                let composer = composer.read(cx);
                let text = composer.value(cx);
                composer
                    .misspellings()
                    .read(cx)
                    .ranges()
                    .iter()
                    .map(|range| text[range.clone()].to_string())
                    .collect::<Vec<_>>()
            })
        };
        cx.update(|window, cx| {
            use gpui_kit::Focusable as _;
            let input = composer.read(cx).input().clone();
            input.read(cx).focus_handle(cx).focus(window, cx);
        });
        cx.simulate_input("the qick brown, `qick` hello");
        // Not before the pause.
        cx.run_until_parked();
        assert!(underlined(cx).is_empty());
        cx.executor().advance_clock(PAUSE);
        cx.run_until_parked();
        assert_eq!(underlined(cx), ["qick"]);

        cx.update(|window, cx| {
            window.dispatch_action(
                Box::new(IgnoreSpelling {
                    word: "qick".into(),
                }),
                cx,
            )
        });
        cx.run_until_parked();
        assert!(
            underlined(cx).is_empty(),
            "ignored words are not underlined"
        );

        cx.simulate_input(" wrold");
        cx.executor().advance_clock(PAUSE);
        cx.run_until_parked();
        assert_eq!(underlined(cx), ["wrold"]);
        let set_checking = |on: bool, cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|_, cx| {
                SettingsStore::global(cx)
                    .update(cx, |store, cx| store.update(cx, |s| s.check_spelling = on));
            });
            cx.run_until_parked();
        };
        set_checking(false, cx);
        assert!(underlined(cx).is_empty(), "turning it off clears them");
        cx.simulate_input(" agian");
        cx.executor().advance_clock(PAUSE);
        cx.run_until_parked();
        assert!(underlined(cx).is_empty(), "nothing is checked while off");
        set_checking(true, cx);
        assert_eq!(underlined(cx), ["wrold", "agian"]);

        cx.update(|window, cx| {
            window.dispatch_action(
                Box::new(AddToDictionary {
                    word: "agian".into(),
                }),
                cx,
            )
        });
        cx.run_until_parked();
        assert_eq!(underlined(cx), ["wrold"], "added words are not underlined");
        let kept = cx.update(|_, cx| SettingsStore::global(cx).read(cx).get().dictionary.clone());
        assert_eq!(kept, ["agian"], "the settings keep added words");
    }
}
