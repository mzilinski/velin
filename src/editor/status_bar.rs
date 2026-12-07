//! Bottom status bar: sidebar toggle, mode switch, cursor position,
//! word count, and custom buttons.

use gpui::*;
use unicode_segmentation::UnicodeSegmentation;

use super::Editor;
use crate::config::preferences::{StatusBarButton, StatusBarPreferences};
use crate::i18n::I18nStrings;
use crate::theme::Theme;

/// Hover state for the interactive status-bar controls.
#[derive(Default)]
pub(super) struct StatusBarState {
    /// Whether the workspace toggle is hovered.
    pub sidebar_hovered: bool,
    /// Whether the view-mode switch is hovered.
    pub mode_hovered: bool,
    /// ID of the hovered configured button, if any.
    custom_button_hovered: Option<String>,
    /// The document's word count and when it was taken: counting means
    /// serializing the whole document, too much for every frame.
    word_count: Option<(std::time::Instant, usize)>,
    /// Redraws once the shown count may be stale, so it catches up after
    /// the last keystroke.
    word_count_refresh: Option<Task<()>>,
}

/// How old a shown word count may get while the document is redrawn.
const WORD_COUNT_MAX_AGE: std::time::Duration = std::time::Duration::from_millis(400);

/// A ready update gets a minimal bar even when normal status items are hidden.
fn effective_preferences(
    mut prefs: StatusBarPreferences,
    update_ready: bool,
) -> Option<StatusBarPreferences> {
    if !prefs.enabled {
        if !update_ready {
            return None;
        }
        prefs.show_sidebar_toggle = false;
        prefs.show_mode_switch = false;
        prefs.show_cursor_position = false;
        prefs.show_word_count = false;
        prefs.custom_buttons.clear();
    }
    Some(prefs)
}

impl Editor {
    /// Builds the enabled status bar from current preferences and document state.
    pub(super) fn render_status_bar(
        &mut self,
        theme: &Theme,
        strings: &I18nStrings,
        _window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ready = crate::updater::ready_version(cx);
        let prefs = effective_preferences(self.status_bar_preferences(cx), ready.is_some())?;

        let c = &theme.colors;
        let d = &theme.dimensions;

        let mut left_items: Vec<AnyElement> = Vec::new();
        if let Some(version) = ready {
            left_items.push(
                div()
                    .id("status-bar-install-update")
                    .h(px(d.status_bar_height - 4.0))
                    .px(px(6.0))
                    .flex()
                    .items_center()
                    .rounded(px(4.0))
                    .text_size(px(d.status_bar_text_size))
                    .text_color(c.status_bar_text)
                    .hover(|style| style.bg(c.status_bar_button_hover))
                    .cursor_pointer()
                    .child(strings.update_status_ready.replace("{version}", &version))
                    .on_click(
                        cx.listener(|_, _, window, cx| crate::updater::request_install(window, cx)),
                    )
                    .into_any_element(),
            );
        }

        if prefs.show_sidebar_toggle {
            left_items.push(render_sidebar_toggle(
                &mut self.status_bar,
                self.workspace.is_open,
                theme,
                strings,
                cx,
            ));
        }

        if prefs.show_mode_switch {
            left_items.push(render_mode_switch(
                &mut self.status_bar,
                self.view_mode,
                theme,
                strings,
                cx,
            ));
        }

        let mut right_items: Vec<AnyElement> = Vec::new();

        if prefs.show_cursor_position && self.view_mode == super::ViewMode::Source {
            right_items.push(render_cursor(
                self.compute_source_cursor_position(cx),
                theme,
            ));
        }

        if self.is_read_only() {
            right_items.push(
                div()
                    .text_size(px(d.status_bar_text_size))
                    .text_color(c.status_bar_text_dim)
                    .child(strings.status_read_only.clone())
                    .into_any_element(),
            );
        }

        right_items.push(render_line_ending(self.line_ending(), theme, cx));

        if prefs.show_word_count {
            let total_count = self.document_word_count(cx);
            let selection_count = self.selected_markdown_text(cx).as_deref().map(count_words);
            right_items.push(render_word_count(
                selection_count,
                total_count,
                theme,
                strings,
            ));
        }

        for button in &prefs.custom_buttons {
            right_items.push(render_custom_button(
                &mut self.status_bar,
                button,
                theme,
                cx,
            ));
        }

        let bar = div()
            .id("status-bar")
            .h(px(d.status_bar_height))
            .w_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .px(px(d.status_bar_padding_x))
            .bg(c.status_bar_background)
            .border_t(px(1.0))
            .border_color(c.dialog_border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(d.status_bar_item_gap))
                    .children(left_items),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(d.status_bar_item_gap))
                    .children(right_items),
            )
            .into_any_element();

        Some(bar)
    }

    /// Reads the effective status-bar settings.
    fn status_bar_preferences(&self, cx: &App) -> StatusBarPreferences {
        crate::config::preferences::EditorSettings::status_bar_preferences(cx)
    }

    /// Returns (line, col), both 1-based, from the source-mode selection snapshot.
    fn compute_source_cursor_position(&self, cx: &App) -> (usize, usize) {
        let snapshot = self.capture_source_selection_snapshot(cx);
        let cursor_offset = snapshot.range.end;
        let text = self.document.raw_source_text(cx);
        let clamped = cursor_offset.min(text.len());

        let line = text[..clamped].matches('\n').count() + 1;
        let last_newline = text[..clamped].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let col = text[last_newline..clamped].graphemes(true).count() + 1;
        (line, col)
    }
}

/// Builds the workspace drawer toggle and its hover/click handlers.
fn render_sidebar_toggle(
    state: &mut StatusBarState,
    _is_open: bool,
    theme: &Theme,
    strings: &I18nStrings,
    cx: &mut Context<Editor>,
) -> AnyElement {
    let c = &theme.colors;
    let d = &theme.dimensions;

    div()
        .id("status-bar-sidebar-toggle")
        .h(px(d.status_bar_height - 4.0))
        .px(px(6.0))
        .flex()
        .items_center()
        .rounded(px(4.0))
        .bg(if state.sidebar_hovered {
            c.status_bar_button_hover
        } else {
            hsla(0., 0., 0., 0.)
        })
        .cursor_pointer()
        .text_size(px(d.status_bar_text_size))
        .text_color(c.status_bar_text)
        .child(strings.status_bar_files.clone())
        .on_hover(cx.listener(
            |editor: &mut Editor,
             hovered: &bool,
             _window: &mut Window,
             cx: &mut Context<Editor>| {
                editor.status_bar.sidebar_hovered = *hovered;
                cx.notify();
            },
        ))
        .on_click(cx.listener(
            |editor: &mut Editor,
             _: &gpui::ClickEvent,
             window: &mut Window,
             cx: &mut Context<Editor>| {
                editor.toggle_workspace_drawer(window, cx);
            },
        ))
        .into_any_element()
}

/// Builds the control that switches to the opposite editor mode.
fn render_mode_switch(
    state: &mut StatusBarState,
    view_mode: super::ViewMode,
    theme: &Theme,
    strings: &I18nStrings,
    cx: &mut Context<Editor>,
) -> AnyElement {
    let c = &theme.colors;
    let d = &theme.dimensions;

    let label = match view_mode {
        super::ViewMode::Source => strings.status_bar_mode_rendered.clone(),
        super::ViewMode::Rendered => strings.status_bar_mode_source.clone(),
    };

    div()
        .id("status-bar-mode-switch")
        .h(px(d.status_bar_height - 4.0))
        .px(px(6.0))
        .flex()
        .items_center()
        .rounded(px(4.0))
        .bg(if state.mode_hovered {
            c.status_bar_button_hover
        } else {
            hsla(0., 0., 0., 0.)
        })
        .cursor_pointer()
        .text_size(px(d.status_bar_text_size))
        .text_color(c.status_bar_text)
        .child(label)
        .on_hover(cx.listener(
            |editor: &mut Editor,
             hovered: &bool,
             _window: &mut Window,
             cx: &mut Context<Editor>| {
                editor.status_bar.mode_hovered = *hovered;
                cx.notify();
            },
        ))
        .on_click(cx.listener(
            |editor: &mut Editor,
             _: &gpui::ClickEvent,
             _window: &mut Window,
             cx: &mut Context<Editor>| {
                editor.toggle_view_mode_from_ui(cx);
            },
        ))
        .into_any_element()
}

/// "LF" / "CRLF"; a click switches the document's line endings.
fn render_line_ending(
    ending: super::line_endings::LineEnding,
    theme: &Theme,
    cx: &mut Context<Editor>,
) -> AnyElement {
    let c = &theme.colors;
    let d = &theme.dimensions;
    let hover_bg = c.status_bar_button_hover;
    div()
        .id("status-bar-line-ending")
        .h(px(d.status_bar_height - 4.0))
        .px(px(6.0))
        .flex()
        .items_center()
        .rounded(px(4.0))
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .text_size(px(d.status_bar_text_size))
        .text_color(c.status_bar_text)
        .child(ending.label())
        .on_click(cx.listener(
            |editor: &mut Editor, _: &gpui::ClickEvent, _window: &mut Window, cx| {
                editor.toggle_line_ending(cx);
            },
        ))
        .into_any_element()
}

/// Renders a one-based source cursor line and grapheme column.
fn render_cursor((line, col): (usize, usize), theme: &Theme) -> AnyElement {
    let c = &theme.colors;
    let d = &theme.dimensions;

    let label = format!("{} : {}", &line.to_string(), &col.to_string());

    div()
        .text_size(px(d.status_bar_text_size))
        .text_color(c.status_bar_text)
        .child(label)
        .into_any_element()
}

/// Renders total words and, when present, selected words.
impl Editor {
    /// The document's word count, recounted at most every
    /// [`WORD_COUNT_MAX_AGE`]; a younger count is reused and a redraw
    /// scheduled for when it may be stale.
    fn document_word_count(&mut self, cx: &mut Context<Self>) -> usize {
        if let Some((taken, count)) = self.status_bar.word_count
            && taken.elapsed() < WORD_COUNT_MAX_AGE
        {
            if self.status_bar.word_count_refresh.is_none() {
                let wait = WORD_COUNT_MAX_AGE.saturating_sub(taken.elapsed());
                self.status_bar.word_count_refresh = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = this.update(cx, |this, cx| {
                        this.status_bar.word_count_refresh = None;
                        cx.notify();
                    });
                }));
            }
            return count;
        }
        let count = count_words(&self.serialized_document_text(cx));
        self.status_bar.word_count = Some((std::time::Instant::now(), count));
        count
    }
}

fn render_word_count(
    selection_count: Option<usize>,
    total_count: usize,
    theme: &Theme,
    strings: &I18nStrings,
) -> AnyElement {
    let c = &theme.colors;
    let d = &theme.dimensions;

    let label = if let Some(sel) = selection_count {
        format!(
            "{} / {} {}",
            sel, total_count, strings.status_bar_word_count_suffix
        )
    } else {
        format!("{} {}", total_count, strings.status_bar_word_count_suffix)
    };

    div()
        .text_size(px(d.status_bar_text_size))
        .text_color(c.status_bar_text_dim)
        .child(label)
        .into_any_element()
}

/// Builds a configured status-bar label with hover state.
fn render_custom_button(
    state: &mut StatusBarState,
    button: &StatusBarButton,
    theme: &Theme,
    cx: &mut Context<Editor>,
) -> AnyElement {
    let c = &theme.colors;
    let d = &theme.dimensions;

    let id = button.id.clone();
    let hovered = state.custom_button_hovered.as_deref() == Some(&button.id);

    div()
        .id(ElementId::Name(
            format!("status-bar-custom-button-{}", button.id).into(),
        ))
        .h(px(d.status_bar_height - 4.0))
        .px(px(6.0))
        .flex()
        .items_center()
        .rounded(px(4.0))
        .bg(if hovered {
            c.status_bar_button_hover
        } else {
            hsla(0., 0., 0., 0.)
        })
        .cursor_pointer()
        .text_size(px(d.status_bar_text_size))
        .text_color(c.status_bar_text)
        .child(button.label.clone())
        .on_hover(cx.listener(
            move |editor: &mut Editor,
                  hovered: &bool,
                  _window: &mut Window,
                  cx: &mut Context<Editor>| {
                if *hovered {
                    editor.status_bar.custom_button_hovered = Some(id.clone());
                } else if editor.status_bar.custom_button_hovered.as_deref() == Some(&id) {
                    editor.status_bar.custom_button_hovered = None;
                }
                cx.notify();
            },
        ))
        .into_any_element()
}

/// Count words in mixed CJK / Latin text.
///
/// Words in `text`: runs of non-space characters that contain a letter or
/// digit (Markdown markers such as `#`, `-`, `>`, `|` do not count). Every
/// supported CJK character counts separately.
pub(super) fn count_words(text: &str) -> usize {
    let mut count = 0;
    // Inside a run of non-space characters; whether it had a letter/digit.
    let mut in_latin_word = false;
    let mut word_has_alnum = false;

    for ch in text.chars() {
        if is_cjk_char(ch) || ch.is_whitespace() {
            if in_latin_word && word_has_alnum {
                count += 1;
            }
            in_latin_word = false;
            word_has_alnum = false;
            if is_cjk_char(ch) {
                count += 1;
            }
        } else {
            in_latin_word = true;
            word_has_alnum |= ch.is_alphanumeric();
        }
    }
    if in_latin_word && word_has_alnum {
        count += 1;
    }
    count
}

/// Recognizes the CJK ranges counted as individual words by the status bar.
fn is_cjk_char(ch: char) -> bool {
    matches!(
        ch as u32,
        // CJK Unified Ideographs
        0x4E00..=0x9FFF
        // CJK Unified Ideographs Extension A
        | 0x3400..=0x4DBF
        // CJK Unified Ideographs Extension B
        | 0x20000..=0x2A6DF
        // CJK Compatibility Ideographs
        | 0xF900..=0xFAFF
        // CJK Radicals Supplement / Kangxi Radicals
        | 0x2E80..=0x2EFF
        | 0x2F00..=0x2FDF
        // Hiragana / Katakana (Japanese)
        | 0x3040..=0x309F
        | 0x30A0..=0x30FF
        // Hangul Syllables (Korean)
        | 0xAC00..=0xD7AF
    )
}

#[cfg(test)]
mod tests {
    use super::{count_words, effective_preferences};
    use crate::config::preferences::StatusBarPreferences;

    #[test]
    fn updater_ready_button_overrides_hidden_bar_without_enabling_other_items() {
        let prefs = StatusBarPreferences {
            enabled: false,
            ..Default::default()
        };
        assert!(effective_preferences(prefs.clone(), false).is_none());
        let temporary = effective_preferences(prefs.clone(), true).unwrap();
        assert!(!temporary.show_sidebar_toggle && !temporary.show_mode_switch);
        assert!(!temporary.show_word_count && !temporary.show_cursor_position);
        assert!(!prefs.enabled);
    }

    #[test]
    fn empty_text_has_zero_words() {
        assert_eq!(count_words(""), 0);
    }

    #[test]
    fn english_words_are_counted() {
        assert_eq!(count_words("hello world"), 2);
        assert_eq!(count_words("one two three four"), 4);
    }

    #[test]
    fn cjk_characters_are_counted_individually() {
        assert_eq!(count_words("你好世界"), 4);
        assert_eq!(count_words("中文"), 2);
    }

    #[test]
    fn mixed_cjk_and_english() {
        assert_eq!(count_words("hello 世界"), 3);
        // Markdown markers are not words.
        assert_eq!(
            count_words(
                "# Title

- item | ---
> **bold**"
            ),
            3
        );
        assert_eq!(count_words("你好 world foo"), 4);
    }

    #[test]
    fn whitespace_handling() {
        assert_eq!(count_words("  hello   world  "), 2);
        assert_eq!(count_words("   "), 0);
    }
}
