//! Localised UI strings and runtime language selection.
//!
//! This module owns language packs, system-locale matching, and the global
//! manager used by menus and editor UI. Visual styling remains in `theme`.

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context as _, bail};
use gpui::{App, Global};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::config::{
    VelinConfigDirs, object_without_empty_values, prune_empty_json_values, read_json_or_jsonc,
    sanitize_config_file_stem,
};

/// All localisable UI strings for the editor.
#[derive(Debug, Clone, Serialize)]
pub struct I18nStrings {
    /// Marker prepended to the window title when the document is dirty.
    pub dirty_title_marker: String,
    /// Title of the unsaved-changes dialog.
    pub unsaved_changes_title: String,
    /// Body message of the unsaved-changes dialog.
    pub unsaved_changes_message: String,
    /// Label for the "save and close" button.
    pub unsaved_changes_save_and_close: String,
    /// Label for the "discard and close" button.
    pub unsaved_changes_discard_and_close: String,
    /// Label for the "keep editing" button.
    pub unsaved_changes_cancel: String,
    /// Title of the dropped-file replacement dialog.
    pub drop_replace_title: String,
    /// Body message of the dropped-file replacement dialog.
    pub drop_replace_message: String,
    /// Label for saving before replacing the current document.
    pub drop_replace_save_and_replace: String,
    /// Label for replacing the current document without saving.
    pub drop_replace_discard_and_replace: String,
    /// Label for cancelling a dropped-file replacement.
    pub drop_replace_cancel: String,
    /// Prompt detail shown when no supported Markdown file was dropped.
    pub drop_no_markdown_file_message: String,
    /// Label for dismissing simple informational dialogs.
    pub info_dialog_ok: String,
    /// Title shown while an update check is running.
    pub help_check_updates_title: String,
    /// Body text shown while an update check is running.
    pub help_check_updates_message: String,
    /// Title shown when a newer version is available.
    pub update_available_title: String,
    /// Message template for newer-version prompts. Supports `{current}` and `{latest}`.
    pub update_available_message_template: String,
    /// Title shown when the running app is already current.
    pub update_up_to_date_title: String,
    /// Message template for up-to-date prompts. Supports `{current}` and `{latest}`.
    pub update_up_to_date_message_template: String,
    /// Title shown when an update check fails.
    pub update_failed_title: String,
    /// Message template for update-check failures. Supports `{error}`.
    pub update_failed_message_template: String,
    /// Button label for opening the GitHub Releases page.
    pub update_open_release: String,
    /// Button label for dismissing an available-update prompt.
    pub update_later: String,
    /// Download progress, with a `{version}` placeholder.
    pub update_downloading: String,
    /// Prepared-update explanation, with a `{version}` placeholder.
    pub update_ready_message: String,
    /// Explicit installation confirmation button.
    pub update_restart: String,
    /// Status-bar installation button, with a `{version}` placeholder.
    pub update_status_ready: String,
    /// Explains why installation is paused until documents have been saved.
    pub update_save_first_message: String,
    /// General application settings page.
    pub preferences_nav_settings: String,
    /// Opt-in automatic download switch label and explanation.
    pub preferences_updates_auto_download: String,
    pub preferences_updates_auto_download_hint: String,
    /// System Markdown association controls and read-only status messages.
    pub preferences_file_associations: String,
    pub preferences_associate_formats: String,
    pub preferences_file_associations_checking: String,
    pub preferences_file_associations_associated: String,
    pub preferences_file_associations_pending: String,
    /// Supports `{error}` for native diagnostics.
    pub preferences_file_associations_failed: String,
    /// Title of the About dialog.
    pub help_about_title: String,
    /// Supplemental About dialog text shown below the app name and version.
    pub help_about_message: String,
    /// Label for the project repository link in the About dialog.
    pub help_about_github_label: String,
    /// Star request shown in the About dialog.
    pub help_about_star_message: String,
    /// Top-level File menu label.
    pub menu_file: String,
    /// Top-level Export menu label.
    pub menu_export: String,
    /// Top-level Language menu label.
    pub menu_language: String,
    /// Top-level Theme menu label.
    pub menu_theme: String,
    /// Top-level Workspace menu label.
    pub menu_workspace: String,
    /// Top-level Help menu label.
    pub menu_help: String,
    /// Language menu item for importing a custom language pack.
    pub menu_add_language_config: String,
    /// Theme menu item for importing a custom theme pack.
    pub menu_add_theme_config: String,
    /// File menu item for opening a new window.
    pub menu_new_window: String,
    /// File menu item for closing the current window.
    pub menu_close_window: String,
    /// File menu item for opening a new tab in the current window.
    pub menu_new_tab: String,
    /// File menu item for closing the active tab.
    pub menu_close_tab: String,
    /// Tab label used for documents that have not been saved to a file yet.
    pub tab_untitled: String,
    /// File menu item for opening Markdown files.
    pub menu_open_file: String,
    /// File menu item for opening a recent file submenu.
    pub menu_open_recent_file: String,
    /// File menu item for opening app preferences.
    pub menu_preferences: String,
    /// Placeholder item shown when no recent files are recorded.
    pub menu_no_recent_files: String,
    /// File menu item for saving the current document.
    pub menu_save: String,
    /// File menu item for saving the current document to a new path.
    pub menu_save_as: String,
    /// File menu item for quitting the app.
    pub menu_quit: String,
    /// Export menu item for writing an HTML document.
    pub menu_export_html: String,
    /// Export menu item for writing a PDF document.
    pub menu_export_pdf: String,
    /// Help menu item for checking updates.
    pub menu_check_updates: String,
    /// Help menu item for showing About information.
    pub menu_about: String,
    /// Help menu item for installing the CLI tool (symlink to /usr/local/bin).
    pub menu_install_cli_tool: String,
    /// Help menu item for uninstalling the CLI tool.
    pub menu_uninstall_cli_tool: String,
    /// Workspace menu item for opening or closing the workspace drawer.
    pub menu_toggle_workspace: String,
    pub menu_view: String,
    pub menu_auto_pair: String,
    pub menu_focus_mode: String,
    pub menu_typewriter_mode: String,
    pub menu_read_only: String,
    pub status_read_only: String,
    pub menu_spellcheck: String,
    pub menu_spellcheck_language: String,
    pub context_spelling_add: String,
    pub context_spelling_ignore: String,
    pub context_spelling_no_suggestions: String,
    /// Error title when a spell-check dictionary cannot be downloaded.
    pub spelling_download_failed_title: String,
    pub quick_open_placeholder: String,
    pub help_about_origin: String,
    pub menu_quick_start: String,
    pub menu_markdown_reference: String,
    pub menu_keyboard_shortcuts: String,
    pub menu_open_theme_folder: String,
    pub menu_toolbar: String,
    pub workspace_tab_articles: String,
    pub workspace_articles_loading: String,
    pub workspace_tab_links: String,
    pub workspace_links_loading: String,
    pub workspace_backlinks_heading: String,
    pub workspace_backlinks_empty: String,
    pub link_rewrite_title: String,
    pub link_rewrite_message: String,
    pub link_rewrite_button: String,
    pub link_rewrite_cloud_skipped: String,
    pub workspace_tags_document: String,
    pub workspace_tags_all: String,
    pub workspace_outgoing_heading: String,
    pub workspace_outgoing_missing: String,
    pub workspace_mentions_heading: String,
    pub workspace_menu_open_in_new_window: String,
    pub context_menu_search_web: String,
    pub menu_copy_image: String,
    pub menu_set_image_root: String,
    pub menu_insert_image: String,
    pub menu_reveal_image_file: String,
    pub menu_zoom_image: String,
    pub menu_toggle_image_syntax: String,
    pub menu_copy_image_to: String,
    pub menu_move_image_to: String,
    pub menu_delete_image_file: String,
    pub image_menu_no_image: String,
    pub image_menu_no_local_image: String,
    pub image_delete_confirm: String,
    pub image_delete_button: String,
    pub menu_move_document: String,
    pub menu_properties: String,
    pub move_failed_title: String,
    pub properties_path: String,
    pub properties_size: String,
    pub properties_created: String,
    pub properties_modified: String,
    pub properties_words: String,
    pub properties_characters: String,
    pub properties_lines: String,
    pub properties_encoding: String,
    pub properties_not_saved: String,
    pub menu_export_again: String,
    pub menu_export_html_plain: String,
    pub export_again_nothing: String,
    pub menu_autosave: String,
    pub menu_show_backups: String,
    pub backups_none: String,
    pub menu_source_mode: String,
    pub menu_image: String,
    pub menu_upload_image: String,
    pub menu_upload_all_images: String,
    pub image_upload_failed_title: String,
    pub image_upload_no_command: String,
    pub image_upload_nothing: String,
    pub preferences_image_paste_upload: String,
    pub preferences_image_upload_command: String,
    pub preferences_image_upload_help: String,
    pub menu_print: String,
    pub menu_import: String,
    pub pandoc_missing_title: String,
    pub pandoc_missing_message: String,
    pub pandoc_open_download_page: String,
    pub menu_emoji_picker: String,
    pub emoji_search_placeholder: String,
    pub emoji_no_results: String,
    pub menu_smart_punctuation: String,
    pub menu_smart_quotes: String,
    pub menu_smart_dashes: String,
    pub menu_line_endings: String,
    pub menu_line_ending_crlf: String,
    pub menu_line_ending_lf: String,
    pub menu_final_newline: String,
    pub menu_status_bar: String,
    pub menu_toggle_full_screen: String,
    pub menu_always_on_top: String,
    pub menu_actual_size: String,
    pub menu_zoom_in: String,
    pub menu_zoom_out: String,
    pub menu_selection: String,
    pub menu_select_line: String,
    pub menu_select_styled_scope: String,
    pub menu_select_word: String,
    pub menu_select_block: String,
    pub menu_jump_to_selection: String,
    pub menu_delete: String,
    pub menu_delete_word: String,
    pub menu_delete_line: String,
    pub menu_delete_styled_scope: String,
    pub menu_delete_block: String,
    pub workspace_menu_open: String,
    pub workspace_menu_new_file: String,
    pub workspace_menu_new_folder: String,
    pub workspace_menu_rename: String,
    pub workspace_menu_delete: String,
    pub workspace_menu_copy_path: String,
    pub menu_reveal_in_file_manager: String,
    pub menu_reveal_in_sidebar: String,
    pub menu_reload_from_disk: String,
    pub menu_save_all: String,
    pub menu_reopen_closed_tab: String,
    pub menu_clear_recent: String,
    pub menu_delete_file: String,
    pub workspace_name_invalid: String,
    pub workspace_name_exists: String,
    pub workspace_default_file_name: String,
    pub workspace_default_folder_name: String,
    pub workspace_delete_confirm_message: String,
    pub workspace_delete_dirty_message: String,
    pub file_operation_failed_title: String,
    pub reload_confirm_message: String,
    pub reload_confirm_button: String,
    pub menu_edit: String,
    pub menu_copy_as_plain_text: String,
    pub menu_copy_as_html: String,
    pub menu_paste_as_plain_text: String,
    pub menu_paragraph: String,
    pub menu_format: String,
    pub menu_heading_increase: String,
    pub menu_heading_decrease: String,
    pub menu_insert_table: String,
    pub menu_code_block: String,
    pub menu_math_block: String,
    pub menu_quote: String,
    pub menu_ordered_list: String,
    pub menu_bullet_list: String,
    pub menu_task_list: String,
    pub menu_task_status: String,
    pub menu_callout: String,
    pub menu_callout_note: String,
    pub menu_callout_tip: String,
    pub menu_callout_important: String,
    pub menu_callout_warning: String,
    pub menu_callout_caution: String,
    pub menu_link_reference: String,
    pub menu_footnote: String,
    pub menu_horizontal_rule: String,
    pub menu_table_of_contents: String,
    pub menu_front_matter: String,
    pub menu_strikethrough: String,
    pub menu_highlight: String,
    pub menu_superscript: String,
    pub menu_subscript: String,
    pub menu_inline_math: String,
    pub menu_comment: String,
    pub menu_link: String,
    pub menu_clear_format: String,
    pub menu_open_folder: String,
    pub menu_daily_note: String,
    pub graph_empty: String,
    pub graph_all: String,
    pub graph_local: String,
    pub graph_title: String,
    pub graph_filter_placeholder: String,
    pub graph_orphans: String,
    pub graph_colors_none: String,
    pub graph_colors_folder: String,
    pub graph_colors_tag: String,
    pub query_truncated: String,
    pub query_file_column: String,
    pub query_no_results: String,
    pub query_error: String,
    pub query_loading: String,
    pub template_empty: String,
    pub template_placeholder: String,
    pub menu_insert_template: String,
    pub menu_close_folder: String,
    pub open_folder_prompt: String,
    pub workspace_search_placeholder: String,
    pub workspace_search_no_results: String,
    pub workspace_replace_placeholder: String,
    pub workspace_search_whole_word: String,
    pub workspace_search_regex: String,
    pub workspace_search_match_case: String,
    pub workspace_search_toggle_replace: String,
    pub workspace_search_summary: String,
    pub workspace_search_truncated: String,
    pub workspace_search_invalid_regex: String,
    pub workspace_replace_title: String,
    pub workspace_replace_confirm_message: String,
    pub workspace_replace_confirm_button: String,
    pub workspace_replace_done_message: String,
    pub workspace_replace_skipped: String,
    pub workspace_replace_failed: String,
    pub link_rewrite_changed_meanwhile: String,
    pub preferences_shortcut_quick_open: String,
    pub preferences_shortcut_search_workspace: String,
    /// Native file-dialog prompt for opening Markdown files.
    pub open_markdown_files_prompt: String,
    /// Native file-dialog prompt for importing a language pack.
    pub add_language_config_prompt: String,
    /// Native file-dialog prompt for importing a theme pack.
    pub add_theme_config_prompt: String,
    /// Title of the open-file failure prompt.
    pub open_failed_title: String,
    pub export_succeeded_title: String,
    pub export_succeeded_message_template: String,
    pub export_open_file: String,
    pub export_close: String,
    pub export_pdf_browser_missing_title: String,
    pub export_pdf_browser_missing_message: String,
    pub export_as_html_instead: String,
    pub export_cancel: String,
    pub preferences_nav_export: String,
    pub preferences_pdf_paper_size: String,
    pub preferences_pdf_orientation: String,
    pub preferences_pdf_orientation_portrait: String,
    pub preferences_pdf_orientation_landscape: String,
    pub preferences_pdf_margin: String,
    pub preferences_pdf_page_numbers: String,
    /// Title shown when a recent file path no longer exists.
    pub recent_file_missing_title: String,
    /// Message template for missing recent files. Supports `{path}`.
    pub recent_file_missing_message_template: String,
    /// Title of the save failure prompt.
    pub save_failed_title: String,
    /// Title of the export failure prompt.
    pub export_failed_title: String,
    /// Title of the image-paste failure prompt.
    pub image_paste_failed_title: String,
    /// Title for one PicGo failure notice per paste batch.
    pub image_paste_picgo_failed_title: String,
    /// Message shown after the entire batch uses the saved local policy.
    pub image_paste_picgo_fallback_message: String,
    /// Temporary status while an image batch is uploading to PicGo.
    pub image_paste_picgo_waiting: String,
    /// Title of the custom configuration import failure prompt.
    pub config_import_failed_title: String,
    /// Preferences window title.
    pub preferences_window_title: String,
    /// File preferences navigation label.
    pub preferences_nav_file: String,
    /// Theme preferences navigation label.
    pub preferences_nav_theme: String,
    /// Image preferences navigation label.
    pub preferences_nav_image: String,
    /// Shortcut preferences navigation label.
    pub preferences_nav_shortcuts: String,
    /// Startup option field label.
    pub preferences_startup_option: String,
    /// Startup option for creating a new Markdown document.
    pub preferences_startup_new_file: String,
    /// Startup option for opening the last opened Markdown document.
    pub preferences_startup_last_opened_file: String,
    /// Theme preference field label.
    pub preferences_local_theme: String,
    /// Label for the document body font family list.
    pub preferences_font_body: String,
    /// Label for the code font family list.
    pub preferences_font_code: String,
    /// Label for the application UI font family list.
    pub preferences_font_ui: String,
    /// Help text displayed above the font family inputs.
    pub preferences_font_help: String,
    /// Availability warning displayed verbatim when no requested family is installed.
    pub preferences_font_unavailable_template: String,
    /// Validation message for a font list with no nonblank families.
    pub preferences_font_error_empty: String,
    /// Validation message for an unclosed quote in a font family list.
    pub preferences_font_error_unterminated_quote: String,
    /// Image paste behavior field label.
    pub preferences_image_insert_behavior: String,
    /// Image policy label for leaving existing files in place.
    pub preferences_image_paste_none: String,
    /// Image policy label for copying to the document or working directory.
    pub preferences_image_paste_copy_to_document_folder: String,
    /// Image policy label for copying to an `assets` subdirectory.
    pub preferences_image_paste_copy_to_assets_folder: String,
    /// Image policy label for a document-named assets directory.
    pub preferences_image_paste_copy_to_named_assets_folder: String,
    /// Upload images with the local PicGo Server.
    pub preferences_image_paste_picgo: String,
    /// PicGo Server URL field label.
    pub preferences_picgo_server_url: String,
    /// Non-uploading local server check states.
    pub preferences_picgo_checking: String,
    pub preferences_picgo_available: String,
    pub preferences_picgo_legacy: String,
    pub preferences_picgo_unavailable: String,
    /// Save button label in the preferences window.
    pub preferences_save: String,
    /// Cancel button label in the preferences window.
    pub preferences_cancel: String,
    /// Title shown when preferences cannot be saved.
    pub preferences_save_failed_title: String,
    /// Heading for file-related shortcuts.
    pub preferences_shortcuts_group_file: String,
    /// Heading for editing shortcuts.
    pub preferences_shortcuts_group_edit: String,
    /// Heading for navigation shortcuts.
    pub preferences_shortcuts_group_navigation: String,
    /// Heading for inline formatting shortcuts.
    pub preferences_shortcuts_group_formatting: String,
    /// Heading for block editing shortcuts.
    pub preferences_shortcuts_group_block: String,
    /// Heading for uncategorized shortcuts.
    pub preferences_shortcuts_group_other: String,
    /// Button label for recording a replacement shortcut.
    pub preferences_shortcut_record: String,
    /// Button label for restoring a command's default shortcuts.
    pub preferences_shortcut_reset: String,
    /// Label shown while waiting for a shortcut keystroke.
    pub preferences_shortcut_recording: String,
    /// Conflict message with `{command}` replaced by the conflicting command label.
    pub preferences_shortcut_conflict_template: String,
    /// Invalid-binding message with `{shortcut}` replaced by the captured key.
    pub preferences_shortcut_invalid_template: String,
    /// Command label for inserting a newline.
    pub preferences_shortcut_newline: String,
    /// Command label for deleting backward.
    pub preferences_shortcut_delete_back: String,
    /// Command label for deleting forward.
    pub preferences_shortcut_delete: String,
    /// Command label for deleting the previous word.
    pub preferences_shortcut_word_delete_back: String,
    /// Command label for deleting the next word.
    pub preferences_shortcut_word_delete_forward: String,
    /// Command label for focusing the previous block.
    pub preferences_shortcut_focus_prev: String,
    /// Command label for focusing the next block.
    pub preferences_shortcut_focus_next: String,
    /// Command label for moving the caret left.
    pub preferences_shortcut_move_left: String,
    /// Command label for moving the caret right.
    pub preferences_shortcut_move_right: String,
    /// Command label for moving backward by a word.
    pub preferences_shortcut_word_move_left: String,
    /// Command label for moving forward by a word.
    pub preferences_shortcut_word_move_right: String,
    /// Command label for moving to line start.
    pub preferences_shortcut_home: String,
    /// Command label for moving to line end.
    pub preferences_shortcut_end: String,
    /// Command label for upward block navigation.
    pub preferences_shortcut_block_up: String,
    /// Command label for downward block navigation.
    pub preferences_shortcut_block_down: String,
    /// Command label for paging upward.
    pub preferences_shortcut_page_up: String,
    /// Command label for paging downward.
    pub preferences_shortcut_page_down: String,
    /// Command label for jumping to document start.
    pub preferences_shortcut_jump_to_top: String,
    /// Command label for jumping to document end.
    pub preferences_shortcut_jump_to_bottom: String,
    /// Command label for extending selection left.
    pub preferences_shortcut_select_left: String,
    /// Command label for extending selection right.
    pub preferences_shortcut_select_right: String,
    /// Command label for extending selection to the previous word.
    pub preferences_shortcut_word_select_left: String,
    /// Command label for extending selection to the next word.
    pub preferences_shortcut_word_select_right: String,
    /// Command label for selecting to line start.
    pub preferences_shortcut_select_home: String,
    /// Command label for selecting to line end.
    pub preferences_shortcut_select_end: String,
    /// Command label for selecting all content.
    pub preferences_shortcut_select_all: String,
    /// Command label for copying the selection.
    pub preferences_shortcut_copy: String,
    /// Command label for cutting the selection.
    pub preferences_shortcut_cut: String,
    /// Command label for pasting clipboard content.
    pub preferences_shortcut_paste: String,
    /// Command label for undoing an edit.
    pub preferences_shortcut_undo: String,
    /// Command label for redoing an edit.
    pub preferences_shortcut_redo: String,
    /// Command label for applying bold to the selection.
    pub preferences_shortcut_bold_selection: String,
    /// Command label for applying italics to the selection.
    pub preferences_shortcut_italic_selection: String,
    /// Command label for underlining the selection.
    pub preferences_shortcut_underline_selection: String,
    /// Command label for applying inline code to the selection.
    pub preferences_shortcut_code_selection: String,
    /// Command label for indenting a block.
    pub preferences_shortcut_indent_block: String,
    /// Command label for outdenting a block.
    pub preferences_shortcut_outdent_block: String,
    /// Command label for exiting a code block.
    pub preferences_shortcut_exit_code_block: String,
    /// Command label for saving the current document.
    pub preferences_shortcut_save_document: String,
    /// Command label for saving to another path.
    pub preferences_shortcut_save_document_as: String,
    /// Command label for opening a new window.
    pub preferences_shortcut_new_window: String,
    /// Command label for opening a Markdown file.
    pub preferences_shortcut_open_file: String,
    /// Command label for quitting the application.
    pub preferences_shortcut_quit_application: String,
    /// Command label for closing the current window.
    pub preferences_shortcut_close_window: String,
    /// Command label for dismissing transient editor UI.
    pub preferences_shortcut_dismiss_transient_ui: String,
    /// Command label for switching source/rendered mode.
    pub preferences_shortcut_toggle_view_mode: String,
    pub preferences_shortcut_find: String,
    pub preferences_shortcut_find_replace: String,
    pub preferences_shortcut_find_next: String,
    pub preferences_shortcut_find_previous: String,
    /// Find bar search field placeholder.
    pub find_placeholder: String,
    /// Find bar replacement field placeholder.
    pub find_replace_placeholder: String,
    /// Find bar button replacing the current match.
    pub find_replace_one: String,
    /// Find bar button replacing every match.
    pub find_replace_all: String,
    /// Find bar status when the query has no matches.
    pub find_no_results: String,
    /// Find bar match counter; `{current}` and `{total}` are substituted.
    pub find_match_count: String,
    pub context_menu_image_zoom: String,
    /// Tooltip for the find bar case-sensitivity toggle.
    pub find_match_case: String,
    /// Command label for toggling the workspace drawer.
    pub preferences_shortcut_toggle_workspace: String,
    pub preferences_shortcut_set_paragraph: String,
    /// Template; `{level}` is replaced with the heading level 1-6.
    pub preferences_shortcut_set_heading: String,
    pub preferences_shortcut_new_tab: String,
    pub preferences_shortcut_close_tab: String,
    pub preferences_shortcut_next_tab: String,
    pub preferences_shortcut_prev_tab: String,
    /// Workspace drawer Files tab.
    pub workspace_tab_files: String,
    /// Workspace drawer Outline tab.
    pub workspace_tab_outline: String,
    /// Theme menu toggle that switches light/dark themes with the OS appearance.
    pub menu_follow_system_appearance: String,
    /// Title shown when no Markdown file path is available for workspace mode.
    pub workspace_no_file_title: String,
    /// Message shown when no Markdown file path is available for workspace mode.
    pub workspace_no_file_message: String,
    /// Message shown when a workspace directory has no visible Markdown files.
    pub workspace_empty_files: String,
    pub workspace_loading_files: String,
    pub workspace_tree_truncated: String,
    pub open_not_text_message: String,
    /// Message shown when the current document has no headings.
    pub workspace_empty_outline: String,
    /// Title shown when the workspace file tree cannot be scanned.
    pub workspace_scan_failed_title: String,
    /// Title of the link-opening confirmation prompt.
    pub open_link_title: String,
    /// Confirm button for the link-opening prompt.
    pub open_link_open: String,
    /// Cancel button for the link-opening prompt.
    pub open_link_cancel: String,
    /// Compact label shown when rendered mode can switch to source mode.
    pub view_mode_source: String,
    /// Hover label shown when rendered mode can switch to source mode.
    pub view_mode_switch_to_source: String,
    /// Compact label shown when source mode can switch to rendered mode.
    pub view_mode_rendered: String,
    /// Hover label shown when source mode can switch to rendered mode.
    pub view_mode_switch_to_rendered: String,
    /// Root context-menu insert label.
    pub context_menu_insert: String,
    /// Insert submenu item for tables.
    pub context_menu_table: String,
    /// Table-axis menu item for left-aligning a column.
    pub table_axis_align_column_left: String,
    /// Table-axis menu item for left-aligning several selected columns.
    pub table_axis_align_columns_left: String,
    /// Table-axis menu item for center-aligning a column.
    pub table_axis_align_column_center: String,
    /// Table-axis menu item for center-aligning several selected columns.
    pub table_axis_align_columns_center: String,
    /// Table-axis menu item for right-aligning a column.
    pub table_axis_align_column_right: String,
    /// Table-axis menu item for right-aligning several selected columns.
    pub table_axis_align_columns_right: String,
    /// Table-axis menu item for moving a column left.
    pub table_axis_move_column_left: String,
    /// Table-axis menu item for moving several selected columns left.
    pub table_axis_move_columns_left: String,
    /// Table-axis menu item for moving a column right.
    pub table_axis_move_column_right: String,
    /// Table-axis menu item for moving several selected columns right.
    pub table_axis_move_columns_right: String,
    /// Table-axis menu item for deleting a column.
    pub table_axis_delete_column: String,
    /// Table-axis menu item for deleting several selected columns.
    pub table_axis_delete_columns: String,
    /// Table-axis menu item for moving a row up.
    pub table_axis_move_row_up: String,
    /// Table-axis menu item for moving several selected rows up.
    pub table_axis_move_rows_up: String,
    /// Table-axis menu item for moving a row down.
    pub table_axis_move_row_down: String,
    /// Table-axis menu item for moving several selected rows down.
    pub table_axis_move_rows_down: String,
    /// Table-axis menu item for deleting a row.
    pub table_axis_delete_row: String,
    /// Table-axis menu item for deleting several selected rows.
    pub table_axis_delete_rows: String,
    /// Table-axis menu item for inserting an empty row above.
    pub table_axis_insert_row_above: String,
    /// Table-axis menu item for inserting an empty row below.
    pub table_axis_insert_row_below: String,
    /// Table-axis menu item for inserting an empty column to the left.
    pub table_axis_insert_column_left: String,
    /// Table-axis menu item for inserting an empty column to the right.
    pub table_axis_insert_column_right: String,
    /// Table header-row menu item that toggles header styling on the top row.
    pub table_header_row: String,
    /// Title of the table-insert dialog.
    pub table_insert_title: String,
    /// Body text of the table-insert dialog.
    pub table_insert_description: String,
    /// Label for table body rows in the table-insert dialog.
    pub table_insert_body_rows: String,
    /// Label for table columns in the table-insert dialog.
    pub table_insert_columns: String,
    /// Cancel button in the table-insert dialog.
    pub table_insert_cancel: String,
    /// Confirm button in the table-insert dialog.
    pub table_insert_confirm: String,
    /// Placeholder label for rendered images without alt text.
    pub image_placeholder: String,
    /// Loading label for rendered images without alt text.
    pub image_loading_without_alt: String,
    /// Loading label template for rendered images with alt text; `{alt}` is replaced.
    pub image_loading_with_alt_template: String,
    /// Placeholder shown in the code-block language input when no language is set.
    pub code_language_placeholder: String,
    /// Text shown by a `[TOC]` block when the document has no headings.
    pub table_of_contents_empty: String,
    /// Label for the sidebar/files toggle button in the status bar.
    pub status_bar_files: String,
    /// Label for source mode in the status bar mode switch.
    pub status_bar_mode_source: String,
    /// Label for rendered mode in the status bar mode switch.
    pub status_bar_mode_rendered: String,
    /// Suffix shown after the word count number.
    pub status_bar_word_count_suffix: String,
    /// Nav label for the status bar preferences tab.
    pub preferences_nav_status_bar: String,
    /// Label for the status bar enabled toggle.
    pub preferences_status_bar_enabled: String,
    /// Label for the word count toggle.
    pub preferences_status_bar_show_word_count: String,
    /// Label for the cursor position toggle.
    pub preferences_status_bar_show_cursor_position: String,
    /// Label for the sidebar toggle visibility.
    pub preferences_status_bar_show_sidebar_toggle: String,
    /// Label for the mode switch visibility.
    pub preferences_status_bar_show_mode_switch: String,
}

/// Partial string input; absent entries inherit the defaults passed to `into_strings`.
/// Present strings, including empty ones, are retained unless pruned by the caller.
#[derive(Debug, Default, Deserialize)]
struct I18nStringsDe {
    /// Optional dirty-document title marker.
    dirty_title_marker: Option<String>,
    /// Optional unsaved-changes dialog title.
    unsaved_changes_title: Option<String>,
    /// Optional unsaved-changes explanation.
    unsaved_changes_message: Option<String>,
    /// Optional save-and-close label.
    unsaved_changes_save_and_close: Option<String>,
    /// Optional discard-and-close label.
    unsaved_changes_discard_and_close: Option<String>,
    /// Optional keep-editing label.
    unsaved_changes_cancel: Option<String>,
    /// Optional dropped-file replacement title.
    drop_replace_title: Option<String>,
    /// Optional dropped-file replacement explanation.
    drop_replace_message: Option<String>,
    /// Optional save-before-replacement label.
    drop_replace_save_and_replace: Option<String>,
    /// Optional discard-before-replacement label.
    drop_replace_discard_and_replace: Option<String>,
    /// Optional replacement cancellation label.
    drop_replace_cancel: Option<String>,
    /// Optional unsupported-drop message.
    drop_no_markdown_file_message: Option<String>,
    /// Optional informational prompt dismissal label.
    info_dialog_ok: Option<String>,
    /// Optional in-progress update-check title.
    help_check_updates_title: Option<String>,
    /// Optional in-progress update-check message.
    help_check_updates_message: Option<String>,
    /// Optional newer-version prompt title.
    update_available_title: Option<String>,
    /// Optional newer-version message with `{current}` and `{latest}` placeholders.
    update_available_message_template: Option<String>,
    /// Optional current-version prompt title.
    update_up_to_date_title: Option<String>,
    /// Optional current-version message with `{current}` and `{latest}` placeholders.
    update_up_to_date_message_template: Option<String>,
    /// Optional update failure title.
    update_failed_title: Option<String>,
    /// Optional update failure message with an `{error}` placeholder.
    update_failed_message_template: Option<String>,
    /// Optional release-page action label.
    update_open_release: Option<String>,
    /// Optional update postponement label.
    update_later: Option<String>,
    update_downloading: Option<String>,
    update_ready_message: Option<String>,
    update_restart: Option<String>,
    update_status_ready: Option<String>,
    update_save_first_message: Option<String>,
    preferences_nav_settings: Option<String>,
    preferences_updates_auto_download: Option<String>,
    preferences_updates_auto_download_hint: Option<String>,
    preferences_file_associations: Option<String>,
    preferences_associate_formats: Option<String>,
    preferences_file_associations_checking: Option<String>,
    preferences_file_associations_associated: Option<String>,
    preferences_file_associations_pending: Option<String>,
    preferences_file_associations_failed: Option<String>,
    /// Optional About dialog title.
    help_about_title: Option<String>,
    /// Optional supplemental About text.
    help_about_message: Option<String>,
    /// Optional About repository-link label.
    help_about_github_label: Option<String>,
    /// Optional About star-request text.
    help_about_star_message: Option<String>,
    /// Optional File menu title.
    menu_file: Option<String>,
    /// Optional Export menu title.
    menu_export: Option<String>,
    /// Optional Language menu title.
    menu_language: Option<String>,
    /// Optional Theme menu title.
    menu_theme: Option<String>,
    /// Optional Workspace menu title.
    menu_workspace: Option<String>,
    /// Optional Help menu title.
    menu_help: Option<String>,
    /// Optional language-pack import menu label.
    menu_add_language_config: Option<String>,
    /// Optional theme-pack import menu label.
    menu_add_theme_config: Option<String>,
    /// Optional new-window menu label.
    menu_new_window: Option<String>,
    /// Optional close-window menu label.
    menu_close_window: Option<String>,
    menu_new_tab: Option<String>,
    menu_close_tab: Option<String>,
    tab_untitled: Option<String>,
    /// Optional open-file menu label.
    menu_open_file: Option<String>,
    /// Optional recent-file submenu label.
    menu_open_recent_file: Option<String>,
    /// Optional preferences menu label.
    menu_preferences: Option<String>,
    /// Optional empty-history menu label.
    menu_no_recent_files: Option<String>,
    /// Optional save menu label.
    menu_save: Option<String>,
    /// Optional save-as menu label.
    menu_save_as: Option<String>,
    /// Optional quit menu label.
    menu_quit: Option<String>,
    /// Optional HTML export menu label.
    menu_export_html: Option<String>,
    /// Optional PDF export menu label.
    menu_export_pdf: Option<String>,
    /// Optional update-check menu label.
    menu_check_updates: Option<String>,
    /// Optional About menu label.
    menu_about: Option<String>,
    /// Optional CLI installation menu label.
    menu_install_cli_tool: Option<String>,
    /// Optional CLI removal menu label.
    menu_uninstall_cli_tool: Option<String>,
    /// Optional workspace drawer menu label.
    menu_toggle_workspace: Option<String>,
    menu_view: Option<String>,
    menu_auto_pair: Option<String>,
    menu_focus_mode: Option<String>,
    menu_typewriter_mode: Option<String>,
    menu_read_only: Option<String>,
    status_read_only: Option<String>,
    menu_spellcheck: Option<String>,
    menu_spellcheck_language: Option<String>,
    context_spelling_add: Option<String>,
    context_spelling_ignore: Option<String>,
    context_spelling_no_suggestions: Option<String>,
    spelling_download_failed_title: Option<String>,
    quick_open_placeholder: Option<String>,
    help_about_origin: Option<String>,
    menu_quick_start: Option<String>,
    menu_markdown_reference: Option<String>,
    menu_keyboard_shortcuts: Option<String>,
    menu_open_theme_folder: Option<String>,
    menu_toolbar: Option<String>,
    workspace_tab_articles: Option<String>,
    workspace_articles_loading: Option<String>,
    workspace_tab_links: Option<String>,
    workspace_links_loading: Option<String>,
    workspace_backlinks_heading: Option<String>,
    workspace_backlinks_empty: Option<String>,
    link_rewrite_title: Option<String>,
    link_rewrite_message: Option<String>,
    link_rewrite_button: Option<String>,
    link_rewrite_cloud_skipped: Option<String>,
    workspace_tags_document: Option<String>,
    workspace_tags_all: Option<String>,
    workspace_outgoing_heading: Option<String>,
    workspace_outgoing_missing: Option<String>,
    workspace_mentions_heading: Option<String>,
    workspace_menu_open_in_new_window: Option<String>,
    context_menu_search_web: Option<String>,
    menu_copy_image: Option<String>,
    menu_set_image_root: Option<String>,
    menu_insert_image: Option<String>,
    menu_reveal_image_file: Option<String>,
    menu_zoom_image: Option<String>,
    menu_toggle_image_syntax: Option<String>,
    menu_copy_image_to: Option<String>,
    menu_move_image_to: Option<String>,
    menu_delete_image_file: Option<String>,
    image_menu_no_image: Option<String>,
    image_menu_no_local_image: Option<String>,
    image_delete_confirm: Option<String>,
    image_delete_button: Option<String>,
    menu_move_document: Option<String>,
    menu_properties: Option<String>,
    move_failed_title: Option<String>,
    properties_path: Option<String>,
    properties_size: Option<String>,
    properties_created: Option<String>,
    properties_modified: Option<String>,
    properties_words: Option<String>,
    properties_characters: Option<String>,
    properties_lines: Option<String>,
    properties_encoding: Option<String>,
    properties_not_saved: Option<String>,
    menu_export_again: Option<String>,
    menu_export_html_plain: Option<String>,
    export_again_nothing: Option<String>,
    menu_autosave: Option<String>,
    menu_show_backups: Option<String>,
    backups_none: Option<String>,
    menu_source_mode: Option<String>,
    menu_image: Option<String>,
    menu_upload_image: Option<String>,
    menu_upload_all_images: Option<String>,
    image_upload_failed_title: Option<String>,
    image_upload_no_command: Option<String>,
    image_upload_nothing: Option<String>,
    preferences_image_paste_upload: Option<String>,
    preferences_image_upload_command: Option<String>,
    preferences_image_upload_help: Option<String>,
    menu_print: Option<String>,
    menu_import: Option<String>,
    pandoc_missing_title: Option<String>,
    pandoc_missing_message: Option<String>,
    pandoc_open_download_page: Option<String>,
    menu_emoji_picker: Option<String>,
    emoji_search_placeholder: Option<String>,
    emoji_no_results: Option<String>,
    menu_smart_punctuation: Option<String>,
    menu_smart_quotes: Option<String>,
    menu_smart_dashes: Option<String>,
    menu_line_endings: Option<String>,
    menu_line_ending_crlf: Option<String>,
    menu_line_ending_lf: Option<String>,
    menu_final_newline: Option<String>,
    menu_status_bar: Option<String>,
    menu_toggle_full_screen: Option<String>,
    menu_always_on_top: Option<String>,
    menu_actual_size: Option<String>,
    menu_zoom_in: Option<String>,
    menu_zoom_out: Option<String>,
    menu_selection: Option<String>,
    menu_select_line: Option<String>,
    menu_select_styled_scope: Option<String>,
    menu_select_word: Option<String>,
    menu_select_block: Option<String>,
    menu_jump_to_selection: Option<String>,
    menu_delete: Option<String>,
    menu_delete_word: Option<String>,
    menu_delete_line: Option<String>,
    menu_delete_styled_scope: Option<String>,
    menu_delete_block: Option<String>,
    workspace_menu_open: Option<String>,
    workspace_menu_new_file: Option<String>,
    workspace_menu_new_folder: Option<String>,
    workspace_menu_rename: Option<String>,
    workspace_menu_delete: Option<String>,
    workspace_menu_copy_path: Option<String>,
    menu_reveal_in_file_manager: Option<String>,
    menu_reveal_in_sidebar: Option<String>,
    menu_reload_from_disk: Option<String>,
    menu_save_all: Option<String>,
    menu_reopen_closed_tab: Option<String>,
    menu_clear_recent: Option<String>,
    menu_delete_file: Option<String>,
    workspace_name_invalid: Option<String>,
    workspace_name_exists: Option<String>,
    workspace_default_file_name: Option<String>,
    workspace_default_folder_name: Option<String>,
    workspace_delete_confirm_message: Option<String>,
    workspace_delete_dirty_message: Option<String>,
    file_operation_failed_title: Option<String>,
    reload_confirm_message: Option<String>,
    reload_confirm_button: Option<String>,
    menu_edit: Option<String>,
    menu_copy_as_plain_text: Option<String>,
    menu_copy_as_html: Option<String>,
    menu_paste_as_plain_text: Option<String>,
    menu_paragraph: Option<String>,
    menu_format: Option<String>,
    menu_heading_increase: Option<String>,
    menu_heading_decrease: Option<String>,
    menu_insert_table: Option<String>,
    menu_code_block: Option<String>,
    menu_math_block: Option<String>,
    menu_quote: Option<String>,
    menu_ordered_list: Option<String>,
    menu_bullet_list: Option<String>,
    menu_task_list: Option<String>,
    menu_task_status: Option<String>,
    menu_callout: Option<String>,
    menu_callout_note: Option<String>,
    menu_callout_tip: Option<String>,
    menu_callout_important: Option<String>,
    menu_callout_warning: Option<String>,
    menu_callout_caution: Option<String>,
    menu_link_reference: Option<String>,
    menu_footnote: Option<String>,
    menu_horizontal_rule: Option<String>,
    menu_table_of_contents: Option<String>,
    menu_front_matter: Option<String>,
    menu_strikethrough: Option<String>,
    menu_highlight: Option<String>,
    menu_superscript: Option<String>,
    menu_subscript: Option<String>,
    menu_inline_math: Option<String>,
    menu_comment: Option<String>,
    menu_link: Option<String>,
    menu_clear_format: Option<String>,
    menu_open_folder: Option<String>,
    menu_daily_note: Option<String>,
    graph_empty: Option<String>,
    graph_all: Option<String>,
    graph_local: Option<String>,
    graph_title: Option<String>,
    graph_filter_placeholder: Option<String>,
    graph_orphans: Option<String>,
    graph_colors_none: Option<String>,
    graph_colors_folder: Option<String>,
    graph_colors_tag: Option<String>,
    query_truncated: Option<String>,
    query_file_column: Option<String>,
    query_no_results: Option<String>,
    query_error: Option<String>,
    query_loading: Option<String>,
    template_empty: Option<String>,
    template_placeholder: Option<String>,
    menu_insert_template: Option<String>,
    menu_close_folder: Option<String>,
    open_folder_prompt: Option<String>,
    workspace_search_placeholder: Option<String>,
    workspace_search_no_results: Option<String>,
    workspace_replace_placeholder: Option<String>,
    workspace_search_whole_word: Option<String>,
    workspace_search_regex: Option<String>,
    workspace_search_match_case: Option<String>,
    workspace_search_toggle_replace: Option<String>,
    workspace_search_summary: Option<String>,
    workspace_search_truncated: Option<String>,
    workspace_search_invalid_regex: Option<String>,
    workspace_replace_title: Option<String>,
    workspace_replace_confirm_message: Option<String>,
    workspace_replace_confirm_button: Option<String>,
    workspace_replace_done_message: Option<String>,
    workspace_replace_skipped: Option<String>,
    workspace_replace_failed: Option<String>,
    link_rewrite_changed_meanwhile: Option<String>,
    preferences_shortcut_quick_open: Option<String>,
    preferences_shortcut_search_workspace: Option<String>,
    /// Optional native Markdown file-picker prompt.
    open_markdown_files_prompt: Option<String>,
    /// Optional native language-pack picker prompt.
    add_language_config_prompt: Option<String>,
    /// Optional native theme-pack picker prompt.
    add_theme_config_prompt: Option<String>,
    /// Optional file-open failure title.
    open_failed_title: Option<String>,
    export_succeeded_title: Option<String>,
    export_succeeded_message_template: Option<String>,
    export_open_file: Option<String>,
    export_close: Option<String>,
    export_pdf_browser_missing_title: Option<String>,
    export_pdf_browser_missing_message: Option<String>,
    export_as_html_instead: Option<String>,
    export_cancel: Option<String>,
    preferences_nav_export: Option<String>,
    preferences_pdf_paper_size: Option<String>,
    preferences_pdf_orientation: Option<String>,
    preferences_pdf_orientation_portrait: Option<String>,
    preferences_pdf_orientation_landscape: Option<String>,
    preferences_pdf_margin: Option<String>,
    preferences_pdf_page_numbers: Option<String>,
    /// Optional missing-recent-file title.
    recent_file_missing_title: Option<String>,
    /// Optional missing-file message with a `{path}` placeholder.
    recent_file_missing_message_template: Option<String>,
    /// Optional document-save failure title.
    save_failed_title: Option<String>,
    /// Optional export failure title.
    export_failed_title: Option<String>,
    /// Optional image-paste failure title.
    image_paste_failed_title: Option<String>,
    image_paste_picgo_failed_title: Option<String>,
    image_paste_picgo_fallback_message: Option<String>,
    image_paste_picgo_waiting: Option<String>,
    /// Optional pack-import failure title.
    config_import_failed_title: Option<String>,
    /// Optional preferences window title.
    preferences_window_title: Option<String>,
    /// Optional startup settings navigation label.
    preferences_nav_file: Option<String>,
    /// Optional theme settings navigation label.
    preferences_nav_theme: Option<String>,
    /// Optional image settings navigation label.
    preferences_nav_image: Option<String>,
    /// Optional shortcuts navigation label.
    preferences_nav_shortcuts: Option<String>,
    /// Optional startup policy field label.
    preferences_startup_option: Option<String>,
    /// Optional new-document startup choice label.
    preferences_startup_new_file: Option<String>,
    /// Optional recent-document startup choice label.
    preferences_startup_last_opened_file: Option<String>,
    /// Optional theme selector field label.
    preferences_local_theme: Option<String>,
    /// Optional body font family field label.
    preferences_font_body: Option<String>,
    /// Optional code font family field label.
    preferences_font_code: Option<String>,
    /// Optional UI font family field label.
    preferences_font_ui: Option<String>,
    /// Optional font-list help text.
    preferences_font_help: Option<String>,
    /// Optional font availability warning, displayed without placeholder replacement.
    preferences_font_unavailable_template: Option<String>,
    /// Optional empty-font-list error message.
    preferences_font_error_empty: Option<String>,
    /// Optional unclosed-font-quote error message.
    preferences_font_error_unterminated_quote: Option<String>,
    /// Optional image storage policy field label.
    preferences_image_insert_behavior: Option<String>,
    /// Optional leave-image-files-in-place policy label.
    preferences_image_paste_none: Option<String>,
    /// Optional copy-to-document-directory policy label.
    preferences_image_paste_copy_to_document_folder: Option<String>,
    /// Optional copy-to-assets policy label.
    preferences_image_paste_copy_to_assets_folder: Option<String>,
    /// Optional copy-to-named-assets policy label.
    preferences_image_paste_copy_to_named_assets_folder: Option<String>,
    preferences_image_paste_picgo: Option<String>,
    preferences_picgo_server_url: Option<String>,
    preferences_picgo_checking: Option<String>,
    preferences_picgo_available: Option<String>,
    preferences_picgo_legacy: Option<String>,
    preferences_picgo_unavailable: Option<String>,
    /// Optional preferences save label.
    preferences_save: Option<String>,
    /// Optional preferences cancel label.
    preferences_cancel: Option<String>,
    /// Optional preferences write-failure title.
    preferences_save_failed_title: Option<String>,
    /// Optional file shortcut category heading.
    preferences_shortcuts_group_file: Option<String>,
    /// Optional editing shortcut category heading.
    preferences_shortcuts_group_edit: Option<String>,
    /// Optional navigation shortcut category heading.
    preferences_shortcuts_group_navigation: Option<String>,
    /// Optional formatting shortcut category heading.
    preferences_shortcuts_group_formatting: Option<String>,
    /// Optional block shortcut category heading.
    preferences_shortcuts_group_block: Option<String>,
    /// Optional miscellaneous shortcut category heading.
    preferences_shortcuts_group_other: Option<String>,
    /// Optional shortcut recording button label.
    preferences_shortcut_record: Option<String>,
    /// Optional shortcut reset button label.
    preferences_shortcut_reset: Option<String>,
    /// Optional awaiting-keystroke label.
    preferences_shortcut_recording: Option<String>,
    /// Optional shortcut conflict message with a `{command}` placeholder.
    preferences_shortcut_conflict_template: Option<String>,
    /// Optional invalid shortcut message with a `{shortcut}` placeholder.
    preferences_shortcut_invalid_template: Option<String>,
    /// Optional newline command label.
    preferences_shortcut_newline: Option<String>,
    /// Optional backward deletion command label.
    preferences_shortcut_delete_back: Option<String>,
    /// Optional forward deletion command label.
    preferences_shortcut_delete: Option<String>,
    /// Optional previous-word deletion command label.
    preferences_shortcut_word_delete_back: Option<String>,
    /// Optional next-word deletion command label.
    preferences_shortcut_word_delete_forward: Option<String>,
    /// Optional previous-block focus command label.
    preferences_shortcut_focus_prev: Option<String>,
    /// Optional next-block focus command label.
    preferences_shortcut_focus_next: Option<String>,
    /// Optional leftward caret command label.
    preferences_shortcut_move_left: Option<String>,
    /// Optional rightward caret command label.
    preferences_shortcut_move_right: Option<String>,
    /// Optional previous-word movement command label.
    preferences_shortcut_word_move_left: Option<String>,
    /// Optional next-word movement command label.
    preferences_shortcut_word_move_right: Option<String>,
    /// Optional line-start movement command label.
    preferences_shortcut_home: Option<String>,
    /// Optional line-end movement command label.
    preferences_shortcut_end: Option<String>,
    /// Optional upward block navigation command label.
    preferences_shortcut_block_up: Option<String>,
    /// Optional downward block navigation command label.
    preferences_shortcut_block_down: Option<String>,
    /// Optional page-up command label.
    preferences_shortcut_page_up: Option<String>,
    /// Optional page-down command label.
    preferences_shortcut_page_down: Option<String>,
    /// Optional document-start command label.
    preferences_shortcut_jump_to_top: Option<String>,
    /// Optional document-end command label.
    preferences_shortcut_jump_to_bottom: Option<String>,
    /// Optional leftward selection command label.
    preferences_shortcut_select_left: Option<String>,
    /// Optional rightward selection command label.
    preferences_shortcut_select_right: Option<String>,
    /// Optional previous-word selection command label.
    preferences_shortcut_word_select_left: Option<String>,
    /// Optional next-word selection command label.
    preferences_shortcut_word_select_right: Option<String>,
    /// Optional select-to-line-start command label.
    preferences_shortcut_select_home: Option<String>,
    /// Optional select-to-line-end command label.
    preferences_shortcut_select_end: Option<String>,
    /// Optional select-all command label.
    preferences_shortcut_select_all: Option<String>,
    /// Optional copy command label.
    preferences_shortcut_copy: Option<String>,
    /// Optional cut command label.
    preferences_shortcut_cut: Option<String>,
    /// Optional paste command label.
    preferences_shortcut_paste: Option<String>,
    /// Optional undo command label.
    preferences_shortcut_undo: Option<String>,
    /// Optional redo command label.
    preferences_shortcut_redo: Option<String>,
    /// Optional bold-selection command label.
    preferences_shortcut_bold_selection: Option<String>,
    /// Optional italic-selection command label.
    preferences_shortcut_italic_selection: Option<String>,
    /// Optional underline-selection command label.
    preferences_shortcut_underline_selection: Option<String>,
    /// Optional inline-code-selection command label.
    preferences_shortcut_code_selection: Option<String>,
    /// Optional block indentation command label.
    preferences_shortcut_indent_block: Option<String>,
    /// Optional block outdent command label.
    preferences_shortcut_outdent_block: Option<String>,
    /// Optional exit-code-block command label.
    preferences_shortcut_exit_code_block: Option<String>,
    /// Optional document save command label.
    preferences_shortcut_save_document: Option<String>,
    /// Optional save-as command label.
    preferences_shortcut_save_document_as: Option<String>,
    /// Optional new-window command label.
    preferences_shortcut_new_window: Option<String>,
    /// Optional open-file command label.
    preferences_shortcut_open_file: Option<String>,
    /// Optional quit-application command label.
    preferences_shortcut_quit_application: Option<String>,
    /// Optional close-window command label.
    preferences_shortcut_close_window: Option<String>,
    /// Optional transient-UI dismissal command label.
    preferences_shortcut_dismiss_transient_ui: Option<String>,
    /// Optional view-mode toggle command label.
    preferences_shortcut_toggle_view_mode: Option<String>,
    preferences_shortcut_find: Option<String>,
    preferences_shortcut_find_replace: Option<String>,
    preferences_shortcut_find_next: Option<String>,
    preferences_shortcut_find_previous: Option<String>,
    find_placeholder: Option<String>,
    find_replace_placeholder: Option<String>,
    find_replace_one: Option<String>,
    find_replace_all: Option<String>,
    find_no_results: Option<String>,
    find_match_count: Option<String>,
    context_menu_image_zoom: Option<String>,
    find_match_case: Option<String>,
    /// Optional workspace toggle command label.
    preferences_shortcut_toggle_workspace: Option<String>,
    preferences_shortcut_set_paragraph: Option<String>,
    preferences_shortcut_set_heading: Option<String>,
    preferences_shortcut_new_tab: Option<String>,
    preferences_shortcut_close_tab: Option<String>,
    preferences_shortcut_next_tab: Option<String>,
    preferences_shortcut_prev_tab: Option<String>,
    /// Optional workspace Files tab label.
    workspace_tab_files: Option<String>,
    /// Optional workspace Outline tab label.
    workspace_tab_outline: Option<String>,
    menu_follow_system_appearance: Option<String>,
    /// Optional workspace-without-file title.
    workspace_no_file_title: Option<String>,
    /// Optional workspace-without-file message.
    workspace_no_file_message: Option<String>,
    /// Optional empty-workspace-file-list message.
    workspace_empty_files: Option<String>,
    workspace_loading_files: Option<String>,
    workspace_tree_truncated: Option<String>,
    open_not_text_message: Option<String>,
    /// Optional empty-document-outline message.
    workspace_empty_outline: Option<String>,
    /// Optional workspace scan failure title.
    workspace_scan_failed_title: Option<String>,
    /// Optional external-link confirmation title.
    open_link_title: Option<String>,
    /// Optional external-link confirmation button label.
    open_link_open: Option<String>,
    /// Optional external-link cancellation label.
    open_link_cancel: Option<String>,
    /// Optional compact source-mode switch label.
    view_mode_source: Option<String>,
    /// Optional source-mode switch hover label.
    view_mode_switch_to_source: Option<String>,
    /// Optional compact rendered-mode switch label.
    view_mode_rendered: Option<String>,
    /// Optional rendered-mode switch hover label.
    view_mode_switch_to_rendered: Option<String>,
    /// Optional root insert-menu label.
    context_menu_insert: Option<String>,
    /// Optional insert-table submenu label.
    context_menu_table: Option<String>,
    /// Optional left-align-column action label.
    table_axis_align_column_left: Option<String>,
    /// Optional label for left-aligning several selected columns.
    table_axis_align_columns_left: Option<String>,
    /// Optional center-align-column action label.
    table_axis_align_column_center: Option<String>,
    /// Optional label for center-aligning several selected columns.
    table_axis_align_columns_center: Option<String>,
    /// Optional right-align-column action label.
    table_axis_align_column_right: Option<String>,
    /// Optional label for right-aligning several selected columns.
    table_axis_align_columns_right: Option<String>,
    /// Optional move-column-left action label.
    table_axis_move_column_left: Option<String>,
    /// Optional label for moving several selected columns left.
    table_axis_move_columns_left: Option<String>,
    /// Optional move-column-right action label.
    table_axis_move_column_right: Option<String>,
    /// Optional label for moving several selected columns right.
    table_axis_move_columns_right: Option<String>,
    /// Optional delete-column action label.
    table_axis_delete_column: Option<String>,
    /// Optional label for deleting several selected columns.
    table_axis_delete_columns: Option<String>,
    /// Optional move-row-up action label.
    table_axis_move_row_up: Option<String>,
    /// Optional label for moving several selected rows up.
    table_axis_move_rows_up: Option<String>,
    /// Optional move-row-down action label.
    table_axis_move_row_down: Option<String>,
    /// Optional label for moving several selected rows down.
    table_axis_move_rows_down: Option<String>,
    /// Optional delete-row action label.
    table_axis_delete_row: Option<String>,
    /// Optional label for deleting several selected rows.
    table_axis_delete_rows: Option<String>,
    table_axis_insert_row_above: Option<String>,
    table_axis_insert_row_below: Option<String>,
    table_axis_insert_column_left: Option<String>,
    table_axis_insert_column_right: Option<String>,
    /// Optional table header styling toggle label.
    table_header_row: Option<String>,
    /// Optional table insertion dialog title.
    table_insert_title: Option<String>,
    /// Optional table insertion explanation.
    table_insert_description: Option<String>,
    /// Optional table body-row count label.
    table_insert_body_rows: Option<String>,
    /// Optional table column count label.
    table_insert_columns: Option<String>,
    /// Optional table insertion cancellation label.
    table_insert_cancel: Option<String>,
    /// Optional table insertion confirmation label.
    table_insert_confirm: Option<String>,
    /// Optional image label when alt text is absent.
    image_placeholder: Option<String>,
    /// Optional loading-image label without alt text.
    image_loading_without_alt: Option<String>,
    /// Optional loading-image message with an `{alt}` placeholder.
    image_loading_with_alt_template: Option<String>,
    /// Optional code language input placeholder.
    code_language_placeholder: Option<String>,
    table_of_contents_empty: Option<String>,
    /// Optional status bar workspace-toggle label.
    status_bar_files: Option<String>,
    /// Optional status bar source-mode label.
    status_bar_mode_source: Option<String>,
    /// Optional status bar rendered-mode label.
    status_bar_mode_rendered: Option<String>,
    /// Optional word-count suffix.
    status_bar_word_count_suffix: Option<String>,
    /// Optional status bar preferences navigation label.
    preferences_nav_status_bar: Option<String>,
    /// Optional status bar visibility switch label.
    preferences_status_bar_enabled: Option<String>,
    /// Optional word-count visibility switch label.
    preferences_status_bar_show_word_count: Option<String>,
    /// Optional cursor-position visibility switch label.
    preferences_status_bar_show_cursor_position: Option<String>,
    /// Optional workspace-toggle visibility switch label.
    preferences_status_bar_show_sidebar_toggle: Option<String>,
    /// Optional mode-switch visibility switch label.
    preferences_status_bar_show_mode_switch: Option<String>,
}

/// String keys retained when normalizing imported packs; unknown keys are dropped.
const I18N_STRING_KEYS: &[&str] = &[
    "dirty_title_marker",
    "unsaved_changes_title",
    "unsaved_changes_message",
    "unsaved_changes_save_and_close",
    "unsaved_changes_discard_and_close",
    "unsaved_changes_cancel",
    "drop_replace_title",
    "drop_replace_message",
    "drop_replace_save_and_replace",
    "drop_replace_discard_and_replace",
    "drop_replace_cancel",
    "drop_no_markdown_file_message",
    "info_dialog_ok",
    "help_check_updates_title",
    "help_check_updates_message",
    "update_available_title",
    "update_available_message_template",
    "update_up_to_date_title",
    "update_up_to_date_message_template",
    "update_failed_title",
    "update_failed_message_template",
    "update_open_release",
    "update_later",
    "update_downloading",
    "update_ready_message",
    "update_restart",
    "update_status_ready",
    "update_save_first_message",
    "preferences_nav_settings",
    "preferences_updates_auto_download",
    "preferences_updates_auto_download_hint",
    "preferences_file_associations",
    "preferences_associate_formats",
    "preferences_file_associations_checking",
    "preferences_file_associations_associated",
    "preferences_file_associations_pending",
    "preferences_file_associations_failed",
    "help_about_title",
    "help_about_message",
    "help_about_github_label",
    "help_about_star_message",
    "menu_file",
    "menu_export",
    "menu_language",
    "menu_theme",
    "menu_workspace",
    "menu_help",
    "menu_add_language_config",
    "menu_add_theme_config",
    "menu_new_window",
    "menu_close_window",
    "menu_new_tab",
    "menu_close_tab",
    "tab_untitled",
    "menu_open_file",
    "menu_open_recent_file",
    "menu_preferences",
    "menu_no_recent_files",
    "menu_save",
    "menu_save_as",
    "menu_quit",
    "menu_export_html",
    "menu_export_pdf",
    "menu_check_updates",
    "menu_about",
    "menu_install_cli_tool",
    "menu_uninstall_cli_tool",
    "menu_toggle_workspace",
    "menu_view",
    "menu_auto_pair",
    "menu_focus_mode",
    "menu_typewriter_mode",
    "menu_read_only",
    "status_read_only",
    "menu_spellcheck",
    "menu_spellcheck_language",
    "context_spelling_add",
    "context_spelling_ignore",
    "context_spelling_no_suggestions",
    "spelling_download_failed_title",
    "quick_open_placeholder",
    "help_about_origin",
    "menu_quick_start",
    "menu_markdown_reference",
    "menu_keyboard_shortcuts",
    "menu_open_theme_folder",
    "menu_toolbar",
    "workspace_tab_articles",
    "workspace_articles_loading",
    "workspace_tab_links",
    "workspace_links_loading",
    "workspace_backlinks_heading",
    "workspace_backlinks_empty",
    "link_rewrite_title",
    "link_rewrite_message",
    "link_rewrite_button",
    "link_rewrite_cloud_skipped",
    "workspace_tags_document",
    "workspace_tags_all",
    "workspace_outgoing_heading",
    "workspace_outgoing_missing",
    "workspace_mentions_heading",
    "workspace_menu_open_in_new_window",
    "context_menu_search_web",
    "menu_copy_image",
    "menu_set_image_root",
    "menu_insert_image",
    "menu_reveal_image_file",
    "menu_zoom_image",
    "menu_toggle_image_syntax",
    "menu_copy_image_to",
    "menu_move_image_to",
    "menu_delete_image_file",
    "image_menu_no_image",
    "image_menu_no_local_image",
    "image_delete_confirm",
    "image_delete_button",
    "menu_move_document",
    "menu_properties",
    "move_failed_title",
    "properties_path",
    "properties_size",
    "properties_created",
    "properties_modified",
    "properties_words",
    "properties_characters",
    "properties_lines",
    "properties_encoding",
    "properties_not_saved",
    "menu_export_again",
    "menu_export_html_plain",
    "export_again_nothing",
    "menu_autosave",
    "menu_show_backups",
    "backups_none",
    "menu_source_mode",
    "menu_image",
    "menu_upload_image",
    "menu_upload_all_images",
    "image_upload_failed_title",
    "image_upload_no_command",
    "image_upload_nothing",
    "preferences_image_paste_upload",
    "preferences_image_upload_command",
    "preferences_image_upload_help",
    "menu_print",
    "menu_import",
    "pandoc_missing_title",
    "pandoc_missing_message",
    "pandoc_open_download_page",
    "menu_emoji_picker",
    "emoji_search_placeholder",
    "emoji_no_results",
    "menu_smart_punctuation",
    "menu_smart_quotes",
    "menu_smart_dashes",
    "menu_line_endings",
    "menu_line_ending_crlf",
    "menu_line_ending_lf",
    "menu_final_newline",
    "menu_status_bar",
    "menu_toggle_full_screen",
    "menu_always_on_top",
    "menu_actual_size",
    "menu_zoom_in",
    "menu_zoom_out",
    "menu_selection",
    "menu_select_line",
    "menu_select_styled_scope",
    "menu_select_word",
    "menu_select_block",
    "menu_jump_to_selection",
    "menu_delete",
    "menu_delete_word",
    "menu_delete_line",
    "menu_delete_styled_scope",
    "menu_delete_block",
    "workspace_menu_open",
    "workspace_menu_new_file",
    "workspace_menu_new_folder",
    "workspace_menu_rename",
    "workspace_menu_delete",
    "workspace_menu_copy_path",
    "menu_reveal_in_file_manager",
    "menu_reveal_in_sidebar",
    "menu_reload_from_disk",
    "menu_save_all",
    "menu_reopen_closed_tab",
    "menu_clear_recent",
    "menu_delete_file",
    "workspace_name_invalid",
    "workspace_name_exists",
    "workspace_default_file_name",
    "workspace_default_folder_name",
    "workspace_delete_confirm_message",
    "workspace_delete_dirty_message",
    "file_operation_failed_title",
    "reload_confirm_message",
    "reload_confirm_button",
    "menu_edit",
    "menu_copy_as_plain_text",
    "menu_copy_as_html",
    "menu_paste_as_plain_text",
    "menu_paragraph",
    "menu_format",
    "menu_heading_increase",
    "menu_heading_decrease",
    "menu_insert_table",
    "menu_code_block",
    "menu_math_block",
    "menu_quote",
    "menu_ordered_list",
    "menu_bullet_list",
    "menu_task_list",
    "menu_task_status",
    "menu_callout",
    "menu_callout_note",
    "menu_callout_tip",
    "menu_callout_important",
    "menu_callout_warning",
    "menu_callout_caution",
    "menu_link_reference",
    "menu_footnote",
    "menu_horizontal_rule",
    "menu_table_of_contents",
    "menu_front_matter",
    "menu_strikethrough",
    "menu_highlight",
    "menu_superscript",
    "menu_subscript",
    "menu_inline_math",
    "menu_comment",
    "menu_link",
    "menu_clear_format",
    "menu_open_folder",
    "menu_daily_note",
    "graph_empty",
    "graph_all",
    "graph_local",
    "graph_title",
    "graph_filter_placeholder",
    "graph_orphans",
    "graph_colors_none",
    "graph_colors_folder",
    "graph_colors_tag",
    "query_truncated",
    "query_file_column",
    "query_no_results",
    "query_error",
    "query_loading",
    "template_empty",
    "template_placeholder",
    "menu_insert_template",
    "menu_close_folder",
    "open_folder_prompt",
    "workspace_search_placeholder",
    "workspace_search_no_results",
    "workspace_replace_placeholder",
    "workspace_search_whole_word",
    "workspace_search_regex",
    "workspace_search_match_case",
    "workspace_search_toggle_replace",
    "workspace_search_summary",
    "workspace_search_truncated",
    "workspace_search_invalid_regex",
    "workspace_replace_title",
    "workspace_replace_confirm_message",
    "workspace_replace_confirm_button",
    "workspace_replace_done_message",
    "workspace_replace_skipped",
    "workspace_replace_failed",
    "link_rewrite_changed_meanwhile",
    "preferences_shortcut_quick_open",
    "preferences_shortcut_search_workspace",
    "open_markdown_files_prompt",
    "add_language_config_prompt",
    "add_theme_config_prompt",
    "open_failed_title",
    "export_succeeded_title",
    "export_succeeded_message_template",
    "export_open_file",
    "export_close",
    "export_pdf_browser_missing_title",
    "export_pdf_browser_missing_message",
    "export_as_html_instead",
    "export_cancel",
    "preferences_nav_export",
    "preferences_pdf_paper_size",
    "preferences_pdf_orientation",
    "preferences_pdf_orientation_portrait",
    "preferences_pdf_orientation_landscape",
    "preferences_pdf_margin",
    "preferences_pdf_page_numbers",
    "recent_file_missing_title",
    "recent_file_missing_message_template",
    "save_failed_title",
    "export_failed_title",
    "image_paste_failed_title",
    "image_paste_picgo_failed_title",
    "image_paste_picgo_fallback_message",
    "image_paste_picgo_waiting",
    "config_import_failed_title",
    "preferences_window_title",
    "preferences_nav_file",
    "preferences_nav_theme",
    "preferences_nav_image",
    "preferences_nav_shortcuts",
    "preferences_startup_option",
    "preferences_startup_new_file",
    "preferences_startup_last_opened_file",
    "preferences_local_theme",
    "preferences_font_body",
    "preferences_font_code",
    "preferences_font_ui",
    "preferences_font_help",
    "preferences_font_unavailable_template",
    "preferences_font_error_empty",
    "preferences_font_error_unterminated_quote",
    "preferences_image_insert_behavior",
    "preferences_image_paste_none",
    "preferences_image_paste_copy_to_document_folder",
    "preferences_image_paste_copy_to_assets_folder",
    "preferences_image_paste_copy_to_named_assets_folder",
    "preferences_image_paste_picgo",
    "preferences_picgo_server_url",
    "preferences_picgo_checking",
    "preferences_picgo_available",
    "preferences_picgo_legacy",
    "preferences_picgo_unavailable",
    "preferences_save",
    "preferences_cancel",
    "preferences_save_failed_title",
    "preferences_shortcuts_group_file",
    "preferences_shortcuts_group_edit",
    "preferences_shortcuts_group_navigation",
    "preferences_shortcuts_group_formatting",
    "preferences_shortcuts_group_block",
    "preferences_shortcuts_group_other",
    "preferences_shortcut_record",
    "preferences_shortcut_reset",
    "preferences_shortcut_recording",
    "preferences_shortcut_conflict_template",
    "preferences_shortcut_invalid_template",
    "preferences_shortcut_newline",
    "preferences_shortcut_delete_back",
    "preferences_shortcut_delete",
    "preferences_shortcut_word_delete_back",
    "preferences_shortcut_word_delete_forward",
    "preferences_shortcut_focus_prev",
    "preferences_shortcut_focus_next",
    "preferences_shortcut_move_left",
    "preferences_shortcut_move_right",
    "preferences_shortcut_word_move_left",
    "preferences_shortcut_word_move_right",
    "preferences_shortcut_home",
    "preferences_shortcut_end",
    "preferences_shortcut_block_up",
    "preferences_shortcut_block_down",
    "preferences_shortcut_page_up",
    "preferences_shortcut_page_down",
    "preferences_shortcut_jump_to_top",
    "preferences_shortcut_jump_to_bottom",
    "preferences_shortcut_select_left",
    "preferences_shortcut_select_right",
    "preferences_shortcut_word_select_left",
    "preferences_shortcut_word_select_right",
    "preferences_shortcut_select_home",
    "preferences_shortcut_select_end",
    "preferences_shortcut_select_all",
    "preferences_shortcut_copy",
    "preferences_shortcut_cut",
    "preferences_shortcut_paste",
    "preferences_shortcut_undo",
    "preferences_shortcut_redo",
    "preferences_shortcut_bold_selection",
    "preferences_shortcut_italic_selection",
    "preferences_shortcut_underline_selection",
    "preferences_shortcut_code_selection",
    "preferences_shortcut_indent_block",
    "preferences_shortcut_outdent_block",
    "preferences_shortcut_exit_code_block",
    "preferences_shortcut_save_document",
    "preferences_shortcut_save_document_as",
    "preferences_shortcut_new_window",
    "preferences_shortcut_open_file",
    "preferences_shortcut_quit_application",
    "preferences_shortcut_close_window",
    "preferences_shortcut_dismiss_transient_ui",
    "preferences_shortcut_toggle_view_mode",
    "preferences_shortcut_find",
    "preferences_shortcut_find_replace",
    "preferences_shortcut_find_next",
    "preferences_shortcut_find_previous",
    "find_placeholder",
    "find_replace_placeholder",
    "find_replace_one",
    "find_replace_all",
    "find_no_results",
    "find_match_count",
    "context_menu_image_zoom",
    "find_match_case",
    "preferences_shortcut_toggle_workspace",
    "preferences_shortcut_set_paragraph",
    "preferences_shortcut_set_heading",
    "preferences_shortcut_new_tab",
    "preferences_shortcut_close_tab",
    "preferences_shortcut_next_tab",
    "preferences_shortcut_prev_tab",
    "workspace_tab_files",
    "workspace_tab_outline",
    "menu_follow_system_appearance",
    "workspace_no_file_title",
    "workspace_no_file_message",
    "workspace_empty_files",
    "workspace_loading_files",
    "workspace_tree_truncated",
    "open_not_text_message",
    "workspace_empty_outline",
    "workspace_scan_failed_title",
    "open_link_title",
    "open_link_open",
    "open_link_cancel",
    "view_mode_source",
    "view_mode_switch_to_source",
    "view_mode_rendered",
    "view_mode_switch_to_rendered",
    "context_menu_insert",
    "context_menu_table",
    "table_axis_align_column_left",
    "table_axis_align_columns_left",
    "table_axis_align_column_center",
    "table_axis_align_columns_center",
    "table_axis_align_column_right",
    "table_axis_align_columns_right",
    "table_axis_move_column_left",
    "table_axis_move_columns_left",
    "table_axis_move_column_right",
    "table_axis_move_columns_right",
    "table_axis_delete_column",
    "table_axis_delete_columns",
    "table_axis_move_row_up",
    "table_axis_move_rows_up",
    "table_axis_move_row_down",
    "table_axis_move_rows_down",
    "table_axis_delete_row",
    "table_axis_delete_rows",
    "table_axis_insert_row_above",
    "table_axis_insert_row_below",
    "table_axis_insert_column_left",
    "table_axis_insert_column_right",
    "table_header_row",
    "table_insert_title",
    "table_insert_description",
    "table_insert_body_rows",
    "table_insert_columns",
    "table_insert_cancel",
    "table_insert_confirm",
    "image_placeholder",
    "image_loading_without_alt",
    "image_loading_with_alt_template",
    "code_language_placeholder",
    "table_of_contents_empty",
    "status_bar_files",
    "status_bar_mode_source",
    "status_bar_mode_rendered",
    "status_bar_word_count_suffix",
    "preferences_nav_status_bar",
    "preferences_status_bar_enabled",
    "preferences_status_bar_show_word_count",
    "preferences_status_bar_show_cursor_position",
    "preferences_status_bar_show_sidebar_toggle",
    "preferences_status_bar_show_mode_switch",
];

impl I18nStringsDe {
    /// Completes absent entries from the supplied defaults, retaining present strings verbatim.
    fn into_strings(self, defaults: I18nStrings) -> I18nStrings {
        I18nStrings {
            dirty_title_marker: self
                .dirty_title_marker
                .unwrap_or(defaults.dirty_title_marker),
            unsaved_changes_title: self
                .unsaved_changes_title
                .unwrap_or(defaults.unsaved_changes_title),
            unsaved_changes_message: self
                .unsaved_changes_message
                .unwrap_or(defaults.unsaved_changes_message),
            unsaved_changes_save_and_close: self
                .unsaved_changes_save_and_close
                .unwrap_or(defaults.unsaved_changes_save_and_close),
            unsaved_changes_discard_and_close: self
                .unsaved_changes_discard_and_close
                .unwrap_or(defaults.unsaved_changes_discard_and_close),
            unsaved_changes_cancel: self
                .unsaved_changes_cancel
                .unwrap_or(defaults.unsaved_changes_cancel),
            drop_replace_title: self
                .drop_replace_title
                .unwrap_or(defaults.drop_replace_title),
            drop_replace_message: self
                .drop_replace_message
                .unwrap_or(defaults.drop_replace_message),
            drop_replace_save_and_replace: self
                .drop_replace_save_and_replace
                .unwrap_or(defaults.drop_replace_save_and_replace),
            drop_replace_discard_and_replace: self
                .drop_replace_discard_and_replace
                .unwrap_or(defaults.drop_replace_discard_and_replace),
            drop_replace_cancel: self
                .drop_replace_cancel
                .unwrap_or(defaults.drop_replace_cancel),
            drop_no_markdown_file_message: self
                .drop_no_markdown_file_message
                .unwrap_or(defaults.drop_no_markdown_file_message),
            info_dialog_ok: self.info_dialog_ok.unwrap_or(defaults.info_dialog_ok),
            help_check_updates_title: self
                .help_check_updates_title
                .unwrap_or(defaults.help_check_updates_title),
            help_check_updates_message: self
                .help_check_updates_message
                .unwrap_or(defaults.help_check_updates_message),
            update_available_title: self
                .update_available_title
                .unwrap_or(defaults.update_available_title),
            update_available_message_template: self
                .update_available_message_template
                .unwrap_or(defaults.update_available_message_template),
            update_up_to_date_title: self
                .update_up_to_date_title
                .unwrap_or(defaults.update_up_to_date_title),
            update_up_to_date_message_template: self
                .update_up_to_date_message_template
                .unwrap_or(defaults.update_up_to_date_message_template),
            update_failed_title: self
                .update_failed_title
                .unwrap_or(defaults.update_failed_title),
            update_failed_message_template: self
                .update_failed_message_template
                .unwrap_or(defaults.update_failed_message_template),
            update_open_release: self
                .update_open_release
                .unwrap_or(defaults.update_open_release),
            update_later: self.update_later.unwrap_or(defaults.update_later),
            update_downloading: self
                .update_downloading
                .unwrap_or(defaults.update_downloading),
            update_ready_message: self
                .update_ready_message
                .unwrap_or(defaults.update_ready_message),
            update_restart: self.update_restart.unwrap_or(defaults.update_restart),
            update_status_ready: self
                .update_status_ready
                .unwrap_or(defaults.update_status_ready),
            update_save_first_message: self
                .update_save_first_message
                .unwrap_or(defaults.update_save_first_message),
            preferences_nav_settings: self
                .preferences_nav_settings
                .unwrap_or(defaults.preferences_nav_settings),
            preferences_updates_auto_download: self
                .preferences_updates_auto_download
                .unwrap_or(defaults.preferences_updates_auto_download),
            preferences_updates_auto_download_hint: self
                .preferences_updates_auto_download_hint
                .unwrap_or(defaults.preferences_updates_auto_download_hint),
            preferences_file_associations: self
                .preferences_file_associations
                .unwrap_or(defaults.preferences_file_associations),
            preferences_associate_formats: self
                .preferences_associate_formats
                .unwrap_or(defaults.preferences_associate_formats),
            preferences_file_associations_checking: self
                .preferences_file_associations_checking
                .unwrap_or(defaults.preferences_file_associations_checking),
            preferences_file_associations_associated: self
                .preferences_file_associations_associated
                .unwrap_or(defaults.preferences_file_associations_associated),
            preferences_file_associations_pending: self
                .preferences_file_associations_pending
                .unwrap_or(defaults.preferences_file_associations_pending),
            preferences_file_associations_failed: self
                .preferences_file_associations_failed
                .unwrap_or(defaults.preferences_file_associations_failed),
            help_about_title: self.help_about_title.unwrap_or(defaults.help_about_title),
            help_about_message: self
                .help_about_message
                .unwrap_or(defaults.help_about_message),
            help_about_github_label: self
                .help_about_github_label
                .unwrap_or(defaults.help_about_github_label),
            help_about_star_message: self
                .help_about_star_message
                .unwrap_or(defaults.help_about_star_message),
            menu_file: self.menu_file.unwrap_or(defaults.menu_file),
            menu_export: self.menu_export.unwrap_or(defaults.menu_export),
            menu_language: self.menu_language.unwrap_or(defaults.menu_language),
            menu_theme: self.menu_theme.unwrap_or(defaults.menu_theme),
            menu_workspace: self.menu_workspace.unwrap_or(defaults.menu_workspace),
            menu_help: self.menu_help.unwrap_or(defaults.menu_help),
            menu_add_language_config: self
                .menu_add_language_config
                .unwrap_or(defaults.menu_add_language_config),
            menu_add_theme_config: self
                .menu_add_theme_config
                .unwrap_or(defaults.menu_add_theme_config),
            menu_new_window: self.menu_new_window.unwrap_or(defaults.menu_new_window),
            menu_close_window: self.menu_close_window.unwrap_or(defaults.menu_close_window),
            menu_new_tab: self.menu_new_tab.unwrap_or(defaults.menu_new_tab),
            menu_close_tab: self.menu_close_tab.unwrap_or(defaults.menu_close_tab),
            tab_untitled: self.tab_untitled.unwrap_or(defaults.tab_untitled),
            menu_open_file: self.menu_open_file.unwrap_or(defaults.menu_open_file),
            menu_open_recent_file: self
                .menu_open_recent_file
                .unwrap_or(defaults.menu_open_recent_file),
            menu_preferences: self.menu_preferences.unwrap_or(defaults.menu_preferences),
            menu_no_recent_files: self
                .menu_no_recent_files
                .unwrap_or(defaults.menu_no_recent_files),
            menu_save: self.menu_save.unwrap_or(defaults.menu_save),
            menu_save_as: self.menu_save_as.unwrap_or(defaults.menu_save_as),
            menu_quit: self.menu_quit.unwrap_or(defaults.menu_quit),
            menu_export_html: self.menu_export_html.unwrap_or(defaults.menu_export_html),
            menu_export_pdf: self.menu_export_pdf.unwrap_or(defaults.menu_export_pdf),
            menu_check_updates: self
                .menu_check_updates
                .unwrap_or(defaults.menu_check_updates),
            menu_about: self.menu_about.unwrap_or(defaults.menu_about),
            menu_install_cli_tool: self
                .menu_install_cli_tool
                .unwrap_or(defaults.menu_install_cli_tool),
            menu_uninstall_cli_tool: self
                .menu_uninstall_cli_tool
                .unwrap_or(defaults.menu_uninstall_cli_tool),
            menu_toggle_workspace: self
                .menu_toggle_workspace
                .unwrap_or(defaults.menu_toggle_workspace),
            menu_view: self.menu_view.unwrap_or(defaults.menu_view),
            menu_auto_pair: self.menu_auto_pair.unwrap_or(defaults.menu_auto_pair),
            menu_focus_mode: self.menu_focus_mode.unwrap_or(defaults.menu_focus_mode),
            menu_typewriter_mode: self
                .menu_typewriter_mode
                .unwrap_or(defaults.menu_typewriter_mode),
            menu_read_only: self.menu_read_only.unwrap_or(defaults.menu_read_only),
            status_read_only: self.status_read_only.unwrap_or(defaults.status_read_only),
            menu_spellcheck: self.menu_spellcheck.unwrap_or(defaults.menu_spellcheck),
            menu_spellcheck_language: self
                .menu_spellcheck_language
                .unwrap_or(defaults.menu_spellcheck_language),
            context_spelling_add: self
                .context_spelling_add
                .unwrap_or(defaults.context_spelling_add),
            context_spelling_ignore: self
                .context_spelling_ignore
                .unwrap_or(defaults.context_spelling_ignore),
            context_spelling_no_suggestions: self
                .context_spelling_no_suggestions
                .unwrap_or(defaults.context_spelling_no_suggestions),
            spelling_download_failed_title: self
                .spelling_download_failed_title
                .unwrap_or(defaults.spelling_download_failed_title),
            quick_open_placeholder: self
                .quick_open_placeholder
                .unwrap_or(defaults.quick_open_placeholder),
            help_about_origin: self.help_about_origin.unwrap_or(defaults.help_about_origin),
            menu_quick_start: self.menu_quick_start.unwrap_or(defaults.menu_quick_start),
            menu_markdown_reference: self
                .menu_markdown_reference
                .unwrap_or(defaults.menu_markdown_reference),
            menu_keyboard_shortcuts: self
                .menu_keyboard_shortcuts
                .unwrap_or(defaults.menu_keyboard_shortcuts),
            menu_open_theme_folder: self
                .menu_open_theme_folder
                .unwrap_or(defaults.menu_open_theme_folder),
            menu_toolbar: self.menu_toolbar.unwrap_or(defaults.menu_toolbar),
            workspace_tab_articles: self
                .workspace_tab_articles
                .unwrap_or(defaults.workspace_tab_articles),
            workspace_articles_loading: self
                .workspace_articles_loading
                .unwrap_or(defaults.workspace_articles_loading),
            workspace_tab_links: self
                .workspace_tab_links
                .unwrap_or(defaults.workspace_tab_links),
            workspace_links_loading: self
                .workspace_links_loading
                .unwrap_or(defaults.workspace_links_loading),
            workspace_backlinks_heading: self
                .workspace_backlinks_heading
                .unwrap_or(defaults.workspace_backlinks_heading),
            workspace_backlinks_empty: self
                .workspace_backlinks_empty
                .unwrap_or(defaults.workspace_backlinks_empty),
            link_rewrite_title: self
                .link_rewrite_title
                .unwrap_or(defaults.link_rewrite_title),
            link_rewrite_message: self
                .link_rewrite_message
                .unwrap_or(defaults.link_rewrite_message),
            link_rewrite_button: self
                .link_rewrite_button
                .unwrap_or(defaults.link_rewrite_button),
            link_rewrite_cloud_skipped: self
                .link_rewrite_cloud_skipped
                .unwrap_or(defaults.link_rewrite_cloud_skipped),
            workspace_tags_document: self
                .workspace_tags_document
                .unwrap_or(defaults.workspace_tags_document),
            workspace_tags_all: self
                .workspace_tags_all
                .unwrap_or(defaults.workspace_tags_all),
            workspace_outgoing_heading: self
                .workspace_outgoing_heading
                .unwrap_or(defaults.workspace_outgoing_heading),
            workspace_outgoing_missing: self
                .workspace_outgoing_missing
                .unwrap_or(defaults.workspace_outgoing_missing),
            workspace_mentions_heading: self
                .workspace_mentions_heading
                .unwrap_or(defaults.workspace_mentions_heading),
            workspace_menu_open_in_new_window: self
                .workspace_menu_open_in_new_window
                .unwrap_or(defaults.workspace_menu_open_in_new_window),
            context_menu_search_web: self
                .context_menu_search_web
                .unwrap_or(defaults.context_menu_search_web),
            menu_copy_image: self.menu_copy_image.unwrap_or(defaults.menu_copy_image),
            menu_set_image_root: self
                .menu_set_image_root
                .unwrap_or(defaults.menu_set_image_root),
            menu_insert_image: self.menu_insert_image.unwrap_or(defaults.menu_insert_image),
            menu_reveal_image_file: self
                .menu_reveal_image_file
                .unwrap_or(defaults.menu_reveal_image_file),
            menu_zoom_image: self.menu_zoom_image.unwrap_or(defaults.menu_zoom_image),
            menu_toggle_image_syntax: self
                .menu_toggle_image_syntax
                .unwrap_or(defaults.menu_toggle_image_syntax),
            menu_copy_image_to: self
                .menu_copy_image_to
                .unwrap_or(defaults.menu_copy_image_to),
            menu_move_image_to: self
                .menu_move_image_to
                .unwrap_or(defaults.menu_move_image_to),
            menu_delete_image_file: self
                .menu_delete_image_file
                .unwrap_or(defaults.menu_delete_image_file),
            image_menu_no_image: self
                .image_menu_no_image
                .unwrap_or(defaults.image_menu_no_image),
            image_menu_no_local_image: self
                .image_menu_no_local_image
                .unwrap_or(defaults.image_menu_no_local_image),
            image_delete_confirm: self
                .image_delete_confirm
                .unwrap_or(defaults.image_delete_confirm),
            image_delete_button: self
                .image_delete_button
                .unwrap_or(defaults.image_delete_button),
            menu_move_document: self
                .menu_move_document
                .unwrap_or(defaults.menu_move_document),
            menu_properties: self.menu_properties.unwrap_or(defaults.menu_properties),
            move_failed_title: self.move_failed_title.unwrap_or(defaults.move_failed_title),
            properties_path: self.properties_path.unwrap_or(defaults.properties_path),
            properties_size: self.properties_size.unwrap_or(defaults.properties_size),
            properties_created: self
                .properties_created
                .unwrap_or(defaults.properties_created),
            properties_modified: self
                .properties_modified
                .unwrap_or(defaults.properties_modified),
            properties_words: self.properties_words.unwrap_or(defaults.properties_words),
            properties_characters: self
                .properties_characters
                .unwrap_or(defaults.properties_characters),
            properties_lines: self.properties_lines.unwrap_or(defaults.properties_lines),
            properties_encoding: self
                .properties_encoding
                .unwrap_or(defaults.properties_encoding),
            properties_not_saved: self
                .properties_not_saved
                .unwrap_or(defaults.properties_not_saved),
            menu_export_again: self.menu_export_again.unwrap_or(defaults.menu_export_again),
            menu_export_html_plain: self
                .menu_export_html_plain
                .unwrap_or(defaults.menu_export_html_plain),
            export_again_nothing: self
                .export_again_nothing
                .unwrap_or(defaults.export_again_nothing),
            menu_autosave: self.menu_autosave.unwrap_or(defaults.menu_autosave),
            menu_show_backups: self.menu_show_backups.unwrap_or(defaults.menu_show_backups),
            backups_none: self.backups_none.unwrap_or(defaults.backups_none),
            menu_source_mode: self.menu_source_mode.unwrap_or(defaults.menu_source_mode),
            menu_image: self.menu_image.unwrap_or(defaults.menu_image),
            menu_upload_image: self.menu_upload_image.unwrap_or(defaults.menu_upload_image),
            menu_upload_all_images: self
                .menu_upload_all_images
                .unwrap_or(defaults.menu_upload_all_images),
            image_upload_failed_title: self
                .image_upload_failed_title
                .unwrap_or(defaults.image_upload_failed_title),
            image_upload_no_command: self
                .image_upload_no_command
                .unwrap_or(defaults.image_upload_no_command),
            image_upload_nothing: self
                .image_upload_nothing
                .unwrap_or(defaults.image_upload_nothing),
            preferences_image_paste_upload: self
                .preferences_image_paste_upload
                .unwrap_or(defaults.preferences_image_paste_upload),
            preferences_image_upload_command: self
                .preferences_image_upload_command
                .unwrap_or(defaults.preferences_image_upload_command),
            preferences_image_upload_help: self
                .preferences_image_upload_help
                .unwrap_or(defaults.preferences_image_upload_help),
            menu_print: self.menu_print.unwrap_or(defaults.menu_print),
            menu_import: self.menu_import.unwrap_or(defaults.menu_import),
            pandoc_missing_title: self
                .pandoc_missing_title
                .unwrap_or(defaults.pandoc_missing_title),
            pandoc_missing_message: self
                .pandoc_missing_message
                .unwrap_or(defaults.pandoc_missing_message),
            pandoc_open_download_page: self
                .pandoc_open_download_page
                .unwrap_or(defaults.pandoc_open_download_page),
            menu_emoji_picker: self.menu_emoji_picker.unwrap_or(defaults.menu_emoji_picker),
            emoji_search_placeholder: self
                .emoji_search_placeholder
                .unwrap_or(defaults.emoji_search_placeholder),
            emoji_no_results: self.emoji_no_results.unwrap_or(defaults.emoji_no_results),
            menu_smart_punctuation: self
                .menu_smart_punctuation
                .unwrap_or(defaults.menu_smart_punctuation),
            menu_smart_quotes: self.menu_smart_quotes.unwrap_or(defaults.menu_smart_quotes),
            menu_smart_dashes: self.menu_smart_dashes.unwrap_or(defaults.menu_smart_dashes),
            menu_line_endings: self.menu_line_endings.unwrap_or(defaults.menu_line_endings),
            menu_line_ending_crlf: self
                .menu_line_ending_crlf
                .unwrap_or(defaults.menu_line_ending_crlf),
            menu_line_ending_lf: self
                .menu_line_ending_lf
                .unwrap_or(defaults.menu_line_ending_lf),
            menu_final_newline: self
                .menu_final_newline
                .unwrap_or(defaults.menu_final_newline),
            menu_status_bar: self.menu_status_bar.unwrap_or(defaults.menu_status_bar),
            menu_toggle_full_screen: self
                .menu_toggle_full_screen
                .unwrap_or(defaults.menu_toggle_full_screen),
            menu_always_on_top: self
                .menu_always_on_top
                .unwrap_or(defaults.menu_always_on_top),
            menu_actual_size: self.menu_actual_size.unwrap_or(defaults.menu_actual_size),
            menu_zoom_in: self.menu_zoom_in.unwrap_or(defaults.menu_zoom_in),
            menu_zoom_out: self.menu_zoom_out.unwrap_or(defaults.menu_zoom_out),
            menu_selection: self.menu_selection.unwrap_or(defaults.menu_selection),
            menu_select_line: self.menu_select_line.unwrap_or(defaults.menu_select_line),
            menu_select_styled_scope: self
                .menu_select_styled_scope
                .unwrap_or(defaults.menu_select_styled_scope),
            menu_select_word: self.menu_select_word.unwrap_or(defaults.menu_select_word),
            menu_select_block: self.menu_select_block.unwrap_or(defaults.menu_select_block),
            menu_jump_to_selection: self
                .menu_jump_to_selection
                .unwrap_or(defaults.menu_jump_to_selection),
            menu_delete: self.menu_delete.unwrap_or(defaults.menu_delete),
            menu_delete_word: self.menu_delete_word.unwrap_or(defaults.menu_delete_word),
            menu_delete_line: self.menu_delete_line.unwrap_or(defaults.menu_delete_line),
            menu_delete_styled_scope: self
                .menu_delete_styled_scope
                .unwrap_or(defaults.menu_delete_styled_scope),
            menu_delete_block: self.menu_delete_block.unwrap_or(defaults.menu_delete_block),
            workspace_menu_open: self
                .workspace_menu_open
                .unwrap_or(defaults.workspace_menu_open),
            workspace_menu_new_file: self
                .workspace_menu_new_file
                .unwrap_or(defaults.workspace_menu_new_file),
            workspace_menu_new_folder: self
                .workspace_menu_new_folder
                .unwrap_or(defaults.workspace_menu_new_folder),
            workspace_menu_rename: self
                .workspace_menu_rename
                .unwrap_or(defaults.workspace_menu_rename),
            workspace_menu_delete: self
                .workspace_menu_delete
                .unwrap_or(defaults.workspace_menu_delete),
            workspace_menu_copy_path: self
                .workspace_menu_copy_path
                .unwrap_or(defaults.workspace_menu_copy_path),
            menu_reveal_in_file_manager: self
                .menu_reveal_in_file_manager
                .unwrap_or(defaults.menu_reveal_in_file_manager),
            menu_reveal_in_sidebar: self
                .menu_reveal_in_sidebar
                .unwrap_or(defaults.menu_reveal_in_sidebar),
            menu_reload_from_disk: self
                .menu_reload_from_disk
                .unwrap_or(defaults.menu_reload_from_disk),
            menu_save_all: self.menu_save_all.unwrap_or(defaults.menu_save_all),
            menu_reopen_closed_tab: self
                .menu_reopen_closed_tab
                .unwrap_or(defaults.menu_reopen_closed_tab),
            menu_clear_recent: self.menu_clear_recent.unwrap_or(defaults.menu_clear_recent),
            menu_delete_file: self.menu_delete_file.unwrap_or(defaults.menu_delete_file),
            workspace_name_invalid: self
                .workspace_name_invalid
                .unwrap_or(defaults.workspace_name_invalid),
            workspace_name_exists: self
                .workspace_name_exists
                .unwrap_or(defaults.workspace_name_exists),
            workspace_default_file_name: self
                .workspace_default_file_name
                .unwrap_or(defaults.workspace_default_file_name),
            workspace_default_folder_name: self
                .workspace_default_folder_name
                .unwrap_or(defaults.workspace_default_folder_name),
            workspace_delete_confirm_message: self
                .workspace_delete_confirm_message
                .unwrap_or(defaults.workspace_delete_confirm_message),
            workspace_delete_dirty_message: self
                .workspace_delete_dirty_message
                .unwrap_or(defaults.workspace_delete_dirty_message),
            file_operation_failed_title: self
                .file_operation_failed_title
                .unwrap_or(defaults.file_operation_failed_title),
            reload_confirm_message: self
                .reload_confirm_message
                .unwrap_or(defaults.reload_confirm_message),
            reload_confirm_button: self
                .reload_confirm_button
                .unwrap_or(defaults.reload_confirm_button),
            menu_edit: self.menu_edit.unwrap_or(defaults.menu_edit),
            menu_copy_as_plain_text: self
                .menu_copy_as_plain_text
                .unwrap_or(defaults.menu_copy_as_plain_text),
            menu_copy_as_html: self.menu_copy_as_html.unwrap_or(defaults.menu_copy_as_html),
            menu_paste_as_plain_text: self
                .menu_paste_as_plain_text
                .unwrap_or(defaults.menu_paste_as_plain_text),
            menu_paragraph: self.menu_paragraph.unwrap_or(defaults.menu_paragraph),
            menu_format: self.menu_format.unwrap_or(defaults.menu_format),
            menu_heading_increase: self
                .menu_heading_increase
                .unwrap_or(defaults.menu_heading_increase),
            menu_heading_decrease: self
                .menu_heading_decrease
                .unwrap_or(defaults.menu_heading_decrease),
            menu_insert_table: self.menu_insert_table.unwrap_or(defaults.menu_insert_table),
            menu_code_block: self.menu_code_block.unwrap_or(defaults.menu_code_block),
            menu_math_block: self.menu_math_block.unwrap_or(defaults.menu_math_block),
            menu_quote: self.menu_quote.unwrap_or(defaults.menu_quote),
            menu_ordered_list: self.menu_ordered_list.unwrap_or(defaults.menu_ordered_list),
            menu_bullet_list: self.menu_bullet_list.unwrap_or(defaults.menu_bullet_list),
            menu_task_list: self.menu_task_list.unwrap_or(defaults.menu_task_list),
            menu_task_status: self.menu_task_status.unwrap_or(defaults.menu_task_status),
            menu_callout: self.menu_callout.unwrap_or(defaults.menu_callout),
            menu_callout_note: self.menu_callout_note.unwrap_or(defaults.menu_callout_note),
            menu_callout_tip: self.menu_callout_tip.unwrap_or(defaults.menu_callout_tip),
            menu_callout_important: self
                .menu_callout_important
                .unwrap_or(defaults.menu_callout_important),
            menu_callout_warning: self
                .menu_callout_warning
                .unwrap_or(defaults.menu_callout_warning),
            menu_callout_caution: self
                .menu_callout_caution
                .unwrap_or(defaults.menu_callout_caution),
            menu_link_reference: self
                .menu_link_reference
                .unwrap_or(defaults.menu_link_reference),
            menu_footnote: self.menu_footnote.unwrap_or(defaults.menu_footnote),
            menu_horizontal_rule: self
                .menu_horizontal_rule
                .unwrap_or(defaults.menu_horizontal_rule),
            menu_table_of_contents: self
                .menu_table_of_contents
                .unwrap_or(defaults.menu_table_of_contents),
            menu_front_matter: self.menu_front_matter.unwrap_or(defaults.menu_front_matter),
            menu_strikethrough: self
                .menu_strikethrough
                .unwrap_or(defaults.menu_strikethrough),
            menu_highlight: self.menu_highlight.unwrap_or(defaults.menu_highlight),
            menu_superscript: self.menu_superscript.unwrap_or(defaults.menu_superscript),
            menu_subscript: self.menu_subscript.unwrap_or(defaults.menu_subscript),
            menu_inline_math: self.menu_inline_math.unwrap_or(defaults.menu_inline_math),
            menu_comment: self.menu_comment.unwrap_or(defaults.menu_comment),
            menu_link: self.menu_link.unwrap_or(defaults.menu_link),
            menu_clear_format: self.menu_clear_format.unwrap_or(defaults.menu_clear_format),
            menu_open_folder: self.menu_open_folder.unwrap_or(defaults.menu_open_folder),
            menu_daily_note: self.menu_daily_note.unwrap_or(defaults.menu_daily_note),
            graph_empty: self.graph_empty.unwrap_or(defaults.graph_empty),
            graph_all: self.graph_all.unwrap_or(defaults.graph_all),
            graph_local: self.graph_local.unwrap_or(defaults.graph_local),
            graph_title: self.graph_title.unwrap_or(defaults.graph_title),
            graph_filter_placeholder: self
                .graph_filter_placeholder
                .unwrap_or(defaults.graph_filter_placeholder),
            graph_orphans: self.graph_orphans.unwrap_or(defaults.graph_orphans),
            graph_colors_none: self.graph_colors_none.unwrap_or(defaults.graph_colors_none),
            graph_colors_folder: self
                .graph_colors_folder
                .unwrap_or(defaults.graph_colors_folder),
            graph_colors_tag: self.graph_colors_tag.unwrap_or(defaults.graph_colors_tag),
            query_truncated: self.query_truncated.unwrap_or(defaults.query_truncated),
            query_file_column: self.query_file_column.unwrap_or(defaults.query_file_column),
            query_no_results: self.query_no_results.unwrap_or(defaults.query_no_results),
            query_error: self.query_error.unwrap_or(defaults.query_error),
            query_loading: self.query_loading.unwrap_or(defaults.query_loading),
            template_empty: self.template_empty.unwrap_or(defaults.template_empty),
            template_placeholder: self
                .template_placeholder
                .unwrap_or(defaults.template_placeholder),
            menu_insert_template: self
                .menu_insert_template
                .unwrap_or(defaults.menu_insert_template),
            menu_close_folder: self.menu_close_folder.unwrap_or(defaults.menu_close_folder),
            open_folder_prompt: self
                .open_folder_prompt
                .unwrap_or(defaults.open_folder_prompt),
            workspace_search_placeholder: self
                .workspace_search_placeholder
                .unwrap_or(defaults.workspace_search_placeholder),
            workspace_search_no_results: self
                .workspace_search_no_results
                .unwrap_or(defaults.workspace_search_no_results),
            workspace_replace_placeholder: self
                .workspace_replace_placeholder
                .unwrap_or(defaults.workspace_replace_placeholder),
            workspace_search_whole_word: self
                .workspace_search_whole_word
                .unwrap_or(defaults.workspace_search_whole_word),
            workspace_search_regex: self
                .workspace_search_regex
                .unwrap_or(defaults.workspace_search_regex),
            workspace_search_match_case: self
                .workspace_search_match_case
                .unwrap_or(defaults.workspace_search_match_case),
            workspace_search_toggle_replace: self
                .workspace_search_toggle_replace
                .unwrap_or(defaults.workspace_search_toggle_replace),
            workspace_search_summary: self
                .workspace_search_summary
                .unwrap_or(defaults.workspace_search_summary),
            workspace_search_truncated: self
                .workspace_search_truncated
                .unwrap_or(defaults.workspace_search_truncated),
            workspace_search_invalid_regex: self
                .workspace_search_invalid_regex
                .unwrap_or(defaults.workspace_search_invalid_regex),
            workspace_replace_title: self
                .workspace_replace_title
                .unwrap_or(defaults.workspace_replace_title),
            workspace_replace_confirm_message: self
                .workspace_replace_confirm_message
                .unwrap_or(defaults.workspace_replace_confirm_message),
            workspace_replace_confirm_button: self
                .workspace_replace_confirm_button
                .unwrap_or(defaults.workspace_replace_confirm_button),
            workspace_replace_done_message: self
                .workspace_replace_done_message
                .unwrap_or(defaults.workspace_replace_done_message),
            workspace_replace_skipped: self
                .workspace_replace_skipped
                .unwrap_or(defaults.workspace_replace_skipped),
            workspace_replace_failed: self
                .workspace_replace_failed
                .unwrap_or(defaults.workspace_replace_failed),
            link_rewrite_changed_meanwhile: self
                .link_rewrite_changed_meanwhile
                .unwrap_or(defaults.link_rewrite_changed_meanwhile),
            preferences_shortcut_quick_open: self
                .preferences_shortcut_quick_open
                .unwrap_or(defaults.preferences_shortcut_quick_open),
            preferences_shortcut_search_workspace: self
                .preferences_shortcut_search_workspace
                .unwrap_or(defaults.preferences_shortcut_search_workspace),
            open_markdown_files_prompt: self
                .open_markdown_files_prompt
                .unwrap_or(defaults.open_markdown_files_prompt),
            add_language_config_prompt: self
                .add_language_config_prompt
                .unwrap_or(defaults.add_language_config_prompt),
            add_theme_config_prompt: self
                .add_theme_config_prompt
                .unwrap_or(defaults.add_theme_config_prompt),
            open_failed_title: self.open_failed_title.unwrap_or(defaults.open_failed_title),
            export_succeeded_title: self
                .export_succeeded_title
                .unwrap_or(defaults.export_succeeded_title),
            export_succeeded_message_template: self
                .export_succeeded_message_template
                .unwrap_or(defaults.export_succeeded_message_template),
            export_open_file: self.export_open_file.unwrap_or(defaults.export_open_file),
            export_close: self.export_close.unwrap_or(defaults.export_close),
            export_pdf_browser_missing_title: self
                .export_pdf_browser_missing_title
                .unwrap_or(defaults.export_pdf_browser_missing_title),
            export_pdf_browser_missing_message: self
                .export_pdf_browser_missing_message
                .unwrap_or(defaults.export_pdf_browser_missing_message),
            export_as_html_instead: self
                .export_as_html_instead
                .unwrap_or(defaults.export_as_html_instead),
            export_cancel: self.export_cancel.unwrap_or(defaults.export_cancel),
            preferences_nav_export: self
                .preferences_nav_export
                .unwrap_or(defaults.preferences_nav_export),
            preferences_pdf_paper_size: self
                .preferences_pdf_paper_size
                .unwrap_or(defaults.preferences_pdf_paper_size),
            preferences_pdf_orientation: self
                .preferences_pdf_orientation
                .unwrap_or(defaults.preferences_pdf_orientation),
            preferences_pdf_orientation_portrait: self
                .preferences_pdf_orientation_portrait
                .unwrap_or(defaults.preferences_pdf_orientation_portrait),
            preferences_pdf_orientation_landscape: self
                .preferences_pdf_orientation_landscape
                .unwrap_or(defaults.preferences_pdf_orientation_landscape),
            preferences_pdf_margin: self
                .preferences_pdf_margin
                .unwrap_or(defaults.preferences_pdf_margin),
            preferences_pdf_page_numbers: self
                .preferences_pdf_page_numbers
                .unwrap_or(defaults.preferences_pdf_page_numbers),
            recent_file_missing_title: self
                .recent_file_missing_title
                .unwrap_or(defaults.recent_file_missing_title),
            recent_file_missing_message_template: self
                .recent_file_missing_message_template
                .unwrap_or(defaults.recent_file_missing_message_template),
            save_failed_title: self.save_failed_title.unwrap_or(defaults.save_failed_title),
            export_failed_title: self
                .export_failed_title
                .unwrap_or(defaults.export_failed_title),
            image_paste_failed_title: self
                .image_paste_failed_title
                .unwrap_or(defaults.image_paste_failed_title),
            image_paste_picgo_failed_title: self
                .image_paste_picgo_failed_title
                .unwrap_or(defaults.image_paste_picgo_failed_title),
            image_paste_picgo_fallback_message: self
                .image_paste_picgo_fallback_message
                .unwrap_or(defaults.image_paste_picgo_fallback_message),
            image_paste_picgo_waiting: self
                .image_paste_picgo_waiting
                .unwrap_or(defaults.image_paste_picgo_waiting),
            config_import_failed_title: self
                .config_import_failed_title
                .unwrap_or(defaults.config_import_failed_title),
            preferences_window_title: self
                .preferences_window_title
                .unwrap_or(defaults.preferences_window_title),
            preferences_nav_file: self
                .preferences_nav_file
                .unwrap_or(defaults.preferences_nav_file),
            preferences_nav_theme: self
                .preferences_nav_theme
                .unwrap_or(defaults.preferences_nav_theme),
            preferences_nav_image: self
                .preferences_nav_image
                .unwrap_or(defaults.preferences_nav_image),
            preferences_nav_shortcuts: self
                .preferences_nav_shortcuts
                .unwrap_or(defaults.preferences_nav_shortcuts),
            preferences_startup_option: self
                .preferences_startup_option
                .unwrap_or(defaults.preferences_startup_option),
            preferences_startup_new_file: self
                .preferences_startup_new_file
                .unwrap_or(defaults.preferences_startup_new_file),
            preferences_startup_last_opened_file: self
                .preferences_startup_last_opened_file
                .unwrap_or(defaults.preferences_startup_last_opened_file),
            preferences_local_theme: self
                .preferences_local_theme
                .unwrap_or(defaults.preferences_local_theme),
            preferences_font_body: self
                .preferences_font_body
                .unwrap_or(defaults.preferences_font_body),
            preferences_font_code: self
                .preferences_font_code
                .unwrap_or(defaults.preferences_font_code),
            preferences_font_ui: self
                .preferences_font_ui
                .unwrap_or(defaults.preferences_font_ui),
            preferences_font_help: self
                .preferences_font_help
                .unwrap_or(defaults.preferences_font_help),
            preferences_font_unavailable_template: self
                .preferences_font_unavailable_template
                .unwrap_or(defaults.preferences_font_unavailable_template),
            preferences_font_error_empty: self
                .preferences_font_error_empty
                .unwrap_or(defaults.preferences_font_error_empty),
            preferences_font_error_unterminated_quote: self
                .preferences_font_error_unterminated_quote
                .unwrap_or(defaults.preferences_font_error_unterminated_quote),
            preferences_image_insert_behavior: self
                .preferences_image_insert_behavior
                .unwrap_or(defaults.preferences_image_insert_behavior),
            preferences_image_paste_none: self
                .preferences_image_paste_none
                .unwrap_or(defaults.preferences_image_paste_none),
            preferences_image_paste_copy_to_document_folder: self
                .preferences_image_paste_copy_to_document_folder
                .unwrap_or(defaults.preferences_image_paste_copy_to_document_folder),
            preferences_image_paste_copy_to_assets_folder: self
                .preferences_image_paste_copy_to_assets_folder
                .unwrap_or(defaults.preferences_image_paste_copy_to_assets_folder),
            preferences_image_paste_copy_to_named_assets_folder: self
                .preferences_image_paste_copy_to_named_assets_folder
                .unwrap_or(defaults.preferences_image_paste_copy_to_named_assets_folder),
            preferences_image_paste_picgo: self
                .preferences_image_paste_picgo
                .unwrap_or(defaults.preferences_image_paste_picgo),
            preferences_picgo_server_url: self
                .preferences_picgo_server_url
                .unwrap_or(defaults.preferences_picgo_server_url),
            preferences_picgo_checking: self
                .preferences_picgo_checking
                .unwrap_or(defaults.preferences_picgo_checking),
            preferences_picgo_available: self
                .preferences_picgo_available
                .unwrap_or(defaults.preferences_picgo_available),
            preferences_picgo_legacy: self
                .preferences_picgo_legacy
                .unwrap_or(defaults.preferences_picgo_legacy),
            preferences_picgo_unavailable: self
                .preferences_picgo_unavailable
                .unwrap_or(defaults.preferences_picgo_unavailable),
            preferences_save: self.preferences_save.unwrap_or(defaults.preferences_save),
            preferences_cancel: self
                .preferences_cancel
                .unwrap_or(defaults.preferences_cancel),
            preferences_save_failed_title: self
                .preferences_save_failed_title
                .unwrap_or(defaults.preferences_save_failed_title),
            preferences_shortcuts_group_file: self
                .preferences_shortcuts_group_file
                .unwrap_or(defaults.preferences_shortcuts_group_file),
            preferences_shortcuts_group_edit: self
                .preferences_shortcuts_group_edit
                .unwrap_or(defaults.preferences_shortcuts_group_edit),
            preferences_shortcuts_group_navigation: self
                .preferences_shortcuts_group_navigation
                .unwrap_or(defaults.preferences_shortcuts_group_navigation),
            preferences_shortcuts_group_formatting: self
                .preferences_shortcuts_group_formatting
                .unwrap_or(defaults.preferences_shortcuts_group_formatting),
            preferences_shortcuts_group_block: self
                .preferences_shortcuts_group_block
                .unwrap_or(defaults.preferences_shortcuts_group_block),
            preferences_shortcuts_group_other: self
                .preferences_shortcuts_group_other
                .unwrap_or(defaults.preferences_shortcuts_group_other),
            preferences_shortcut_record: self
                .preferences_shortcut_record
                .unwrap_or(defaults.preferences_shortcut_record),
            preferences_shortcut_reset: self
                .preferences_shortcut_reset
                .unwrap_or(defaults.preferences_shortcut_reset),
            preferences_shortcut_recording: self
                .preferences_shortcut_recording
                .unwrap_or(defaults.preferences_shortcut_recording),
            preferences_shortcut_conflict_template: self
                .preferences_shortcut_conflict_template
                .unwrap_or(defaults.preferences_shortcut_conflict_template),
            preferences_shortcut_invalid_template: self
                .preferences_shortcut_invalid_template
                .unwrap_or(defaults.preferences_shortcut_invalid_template),
            preferences_shortcut_newline: self
                .preferences_shortcut_newline
                .unwrap_or(defaults.preferences_shortcut_newline),
            preferences_shortcut_delete_back: self
                .preferences_shortcut_delete_back
                .unwrap_or(defaults.preferences_shortcut_delete_back),
            preferences_shortcut_delete: self
                .preferences_shortcut_delete
                .unwrap_or(defaults.preferences_shortcut_delete),
            preferences_shortcut_word_delete_back: self
                .preferences_shortcut_word_delete_back
                .unwrap_or(defaults.preferences_shortcut_word_delete_back),
            preferences_shortcut_word_delete_forward: self
                .preferences_shortcut_word_delete_forward
                .unwrap_or(defaults.preferences_shortcut_word_delete_forward),
            preferences_shortcut_focus_prev: self
                .preferences_shortcut_focus_prev
                .unwrap_or(defaults.preferences_shortcut_focus_prev),
            preferences_shortcut_focus_next: self
                .preferences_shortcut_focus_next
                .unwrap_or(defaults.preferences_shortcut_focus_next),
            preferences_shortcut_move_left: self
                .preferences_shortcut_move_left
                .unwrap_or(defaults.preferences_shortcut_move_left),
            preferences_shortcut_move_right: self
                .preferences_shortcut_move_right
                .unwrap_or(defaults.preferences_shortcut_move_right),
            preferences_shortcut_word_move_left: self
                .preferences_shortcut_word_move_left
                .unwrap_or(defaults.preferences_shortcut_word_move_left),
            preferences_shortcut_word_move_right: self
                .preferences_shortcut_word_move_right
                .unwrap_or(defaults.preferences_shortcut_word_move_right),
            preferences_shortcut_home: self
                .preferences_shortcut_home
                .unwrap_or(defaults.preferences_shortcut_home),
            preferences_shortcut_end: self
                .preferences_shortcut_end
                .unwrap_or(defaults.preferences_shortcut_end),
            preferences_shortcut_block_up: self
                .preferences_shortcut_block_up
                .unwrap_or(defaults.preferences_shortcut_block_up),
            preferences_shortcut_block_down: self
                .preferences_shortcut_block_down
                .unwrap_or(defaults.preferences_shortcut_block_down),
            preferences_shortcut_page_up: self
                .preferences_shortcut_page_up
                .unwrap_or(defaults.preferences_shortcut_page_up),
            preferences_shortcut_page_down: self
                .preferences_shortcut_page_down
                .unwrap_or(defaults.preferences_shortcut_page_down),
            preferences_shortcut_jump_to_top: self
                .preferences_shortcut_jump_to_top
                .unwrap_or(defaults.preferences_shortcut_jump_to_top),
            preferences_shortcut_jump_to_bottom: self
                .preferences_shortcut_jump_to_bottom
                .unwrap_or(defaults.preferences_shortcut_jump_to_bottom),
            preferences_shortcut_select_left: self
                .preferences_shortcut_select_left
                .unwrap_or(defaults.preferences_shortcut_select_left),
            preferences_shortcut_select_right: self
                .preferences_shortcut_select_right
                .unwrap_or(defaults.preferences_shortcut_select_right),
            preferences_shortcut_word_select_left: self
                .preferences_shortcut_word_select_left
                .unwrap_or(defaults.preferences_shortcut_word_select_left),
            preferences_shortcut_word_select_right: self
                .preferences_shortcut_word_select_right
                .unwrap_or(defaults.preferences_shortcut_word_select_right),
            preferences_shortcut_select_home: self
                .preferences_shortcut_select_home
                .unwrap_or(defaults.preferences_shortcut_select_home),
            preferences_shortcut_select_end: self
                .preferences_shortcut_select_end
                .unwrap_or(defaults.preferences_shortcut_select_end),
            preferences_shortcut_select_all: self
                .preferences_shortcut_select_all
                .unwrap_or(defaults.preferences_shortcut_select_all),
            preferences_shortcut_copy: self
                .preferences_shortcut_copy
                .unwrap_or(defaults.preferences_shortcut_copy),
            preferences_shortcut_cut: self
                .preferences_shortcut_cut
                .unwrap_or(defaults.preferences_shortcut_cut),
            preferences_shortcut_paste: self
                .preferences_shortcut_paste
                .unwrap_or(defaults.preferences_shortcut_paste),
            preferences_shortcut_undo: self
                .preferences_shortcut_undo
                .unwrap_or(defaults.preferences_shortcut_undo),
            preferences_shortcut_redo: self
                .preferences_shortcut_redo
                .unwrap_or(defaults.preferences_shortcut_redo),
            preferences_shortcut_bold_selection: self
                .preferences_shortcut_bold_selection
                .unwrap_or(defaults.preferences_shortcut_bold_selection),
            preferences_shortcut_italic_selection: self
                .preferences_shortcut_italic_selection
                .unwrap_or(defaults.preferences_shortcut_italic_selection),
            preferences_shortcut_underline_selection: self
                .preferences_shortcut_underline_selection
                .unwrap_or(defaults.preferences_shortcut_underline_selection),
            preferences_shortcut_code_selection: self
                .preferences_shortcut_code_selection
                .unwrap_or(defaults.preferences_shortcut_code_selection),
            preferences_shortcut_indent_block: self
                .preferences_shortcut_indent_block
                .unwrap_or(defaults.preferences_shortcut_indent_block),
            preferences_shortcut_outdent_block: self
                .preferences_shortcut_outdent_block
                .unwrap_or(defaults.preferences_shortcut_outdent_block),
            preferences_shortcut_exit_code_block: self
                .preferences_shortcut_exit_code_block
                .unwrap_or(defaults.preferences_shortcut_exit_code_block),
            preferences_shortcut_save_document: self
                .preferences_shortcut_save_document
                .unwrap_or(defaults.preferences_shortcut_save_document),
            preferences_shortcut_save_document_as: self
                .preferences_shortcut_save_document_as
                .unwrap_or(defaults.preferences_shortcut_save_document_as),
            preferences_shortcut_new_window: self
                .preferences_shortcut_new_window
                .unwrap_or(defaults.preferences_shortcut_new_window),
            preferences_shortcut_open_file: self
                .preferences_shortcut_open_file
                .unwrap_or(defaults.preferences_shortcut_open_file),
            preferences_shortcut_quit_application: self
                .preferences_shortcut_quit_application
                .unwrap_or(defaults.preferences_shortcut_quit_application),
            preferences_shortcut_close_window: self
                .preferences_shortcut_close_window
                .unwrap_or(defaults.preferences_shortcut_close_window),
            preferences_shortcut_dismiss_transient_ui: self
                .preferences_shortcut_dismiss_transient_ui
                .unwrap_or(defaults.preferences_shortcut_dismiss_transient_ui),
            preferences_shortcut_toggle_view_mode: self
                .preferences_shortcut_toggle_view_mode
                .unwrap_or(defaults.preferences_shortcut_toggle_view_mode),
            preferences_shortcut_find: self
                .preferences_shortcut_find
                .unwrap_or(defaults.preferences_shortcut_find),
            preferences_shortcut_find_replace: self
                .preferences_shortcut_find_replace
                .unwrap_or(defaults.preferences_shortcut_find_replace),
            preferences_shortcut_find_next: self
                .preferences_shortcut_find_next
                .unwrap_or(defaults.preferences_shortcut_find_next),
            preferences_shortcut_find_previous: self
                .preferences_shortcut_find_previous
                .unwrap_or(defaults.preferences_shortcut_find_previous),
            find_placeholder: self.find_placeholder.unwrap_or(defaults.find_placeholder),
            find_replace_placeholder: self
                .find_replace_placeholder
                .unwrap_or(defaults.find_replace_placeholder),
            find_replace_one: self.find_replace_one.unwrap_or(defaults.find_replace_one),
            find_replace_all: self.find_replace_all.unwrap_or(defaults.find_replace_all),
            find_no_results: self.find_no_results.unwrap_or(defaults.find_no_results),
            find_match_count: self.find_match_count.unwrap_or(defaults.find_match_count),
            context_menu_image_zoom: self
                .context_menu_image_zoom
                .unwrap_or(defaults.context_menu_image_zoom),
            find_match_case: self.find_match_case.unwrap_or(defaults.find_match_case),
            preferences_shortcut_toggle_workspace: self
                .preferences_shortcut_toggle_workspace
                .unwrap_or(defaults.preferences_shortcut_toggle_workspace),
            preferences_shortcut_set_paragraph: self
                .preferences_shortcut_set_paragraph
                .unwrap_or(defaults.preferences_shortcut_set_paragraph),
            preferences_shortcut_set_heading: self
                .preferences_shortcut_set_heading
                .unwrap_or(defaults.preferences_shortcut_set_heading),
            preferences_shortcut_new_tab: self
                .preferences_shortcut_new_tab
                .unwrap_or(defaults.preferences_shortcut_new_tab),
            preferences_shortcut_close_tab: self
                .preferences_shortcut_close_tab
                .unwrap_or(defaults.preferences_shortcut_close_tab),
            preferences_shortcut_next_tab: self
                .preferences_shortcut_next_tab
                .unwrap_or(defaults.preferences_shortcut_next_tab),
            preferences_shortcut_prev_tab: self
                .preferences_shortcut_prev_tab
                .unwrap_or(defaults.preferences_shortcut_prev_tab),
            workspace_tab_files: self
                .workspace_tab_files
                .unwrap_or(defaults.workspace_tab_files),
            workspace_tab_outline: self
                .workspace_tab_outline
                .unwrap_or(defaults.workspace_tab_outline),
            menu_follow_system_appearance: self
                .menu_follow_system_appearance
                .unwrap_or(defaults.menu_follow_system_appearance),
            workspace_no_file_title: self
                .workspace_no_file_title
                .unwrap_or(defaults.workspace_no_file_title),
            workspace_no_file_message: self
                .workspace_no_file_message
                .unwrap_or(defaults.workspace_no_file_message),
            workspace_empty_files: self
                .workspace_empty_files
                .unwrap_or(defaults.workspace_empty_files),
            workspace_loading_files: self
                .workspace_loading_files
                .unwrap_or(defaults.workspace_loading_files),
            workspace_tree_truncated: self
                .workspace_tree_truncated
                .unwrap_or(defaults.workspace_tree_truncated),
            open_not_text_message: self
                .open_not_text_message
                .unwrap_or(defaults.open_not_text_message),
            workspace_empty_outline: self
                .workspace_empty_outline
                .unwrap_or(defaults.workspace_empty_outline),
            workspace_scan_failed_title: self
                .workspace_scan_failed_title
                .unwrap_or(defaults.workspace_scan_failed_title),
            open_link_title: self.open_link_title.unwrap_or(defaults.open_link_title),
            open_link_open: self.open_link_open.unwrap_or(defaults.open_link_open),
            open_link_cancel: self.open_link_cancel.unwrap_or(defaults.open_link_cancel),
            view_mode_source: self.view_mode_source.unwrap_or(defaults.view_mode_source),
            view_mode_switch_to_source: self
                .view_mode_switch_to_source
                .unwrap_or(defaults.view_mode_switch_to_source),
            view_mode_rendered: self
                .view_mode_rendered
                .unwrap_or(defaults.view_mode_rendered),
            view_mode_switch_to_rendered: self
                .view_mode_switch_to_rendered
                .unwrap_or(defaults.view_mode_switch_to_rendered),
            context_menu_insert: self
                .context_menu_insert
                .unwrap_or(defaults.context_menu_insert),
            context_menu_table: self
                .context_menu_table
                .unwrap_or(defaults.context_menu_table),
            table_axis_align_column_left: self
                .table_axis_align_column_left
                .unwrap_or(defaults.table_axis_align_column_left),
            table_axis_align_columns_left: self
                .table_axis_align_columns_left
                .unwrap_or(defaults.table_axis_align_columns_left),
            table_axis_align_column_center: self
                .table_axis_align_column_center
                .unwrap_or(defaults.table_axis_align_column_center),
            table_axis_align_columns_center: self
                .table_axis_align_columns_center
                .unwrap_or(defaults.table_axis_align_columns_center),
            table_axis_align_column_right: self
                .table_axis_align_column_right
                .unwrap_or(defaults.table_axis_align_column_right),
            table_axis_align_columns_right: self
                .table_axis_align_columns_right
                .unwrap_or(defaults.table_axis_align_columns_right),
            table_axis_move_column_left: self
                .table_axis_move_column_left
                .unwrap_or(defaults.table_axis_move_column_left),
            table_axis_move_columns_left: self
                .table_axis_move_columns_left
                .unwrap_or(defaults.table_axis_move_columns_left),
            table_axis_move_column_right: self
                .table_axis_move_column_right
                .unwrap_or(defaults.table_axis_move_column_right),
            table_axis_move_columns_right: self
                .table_axis_move_columns_right
                .unwrap_or(defaults.table_axis_move_columns_right),
            table_axis_delete_column: self
                .table_axis_delete_column
                .unwrap_or(defaults.table_axis_delete_column),
            table_axis_delete_columns: self
                .table_axis_delete_columns
                .unwrap_or(defaults.table_axis_delete_columns),
            table_axis_move_row_up: self
                .table_axis_move_row_up
                .unwrap_or(defaults.table_axis_move_row_up),
            table_axis_move_rows_up: self
                .table_axis_move_rows_up
                .unwrap_or(defaults.table_axis_move_rows_up),
            table_axis_move_row_down: self
                .table_axis_move_row_down
                .unwrap_or(defaults.table_axis_move_row_down),
            table_axis_move_rows_down: self
                .table_axis_move_rows_down
                .unwrap_or(defaults.table_axis_move_rows_down),
            table_axis_delete_row: self
                .table_axis_delete_row
                .unwrap_or(defaults.table_axis_delete_row),
            table_axis_delete_rows: self
                .table_axis_delete_rows
                .unwrap_or(defaults.table_axis_delete_rows),
            table_axis_insert_row_above: self
                .table_axis_insert_row_above
                .unwrap_or(defaults.table_axis_insert_row_above),
            table_axis_insert_row_below: self
                .table_axis_insert_row_below
                .unwrap_or(defaults.table_axis_insert_row_below),
            table_axis_insert_column_left: self
                .table_axis_insert_column_left
                .unwrap_or(defaults.table_axis_insert_column_left),
            table_axis_insert_column_right: self
                .table_axis_insert_column_right
                .unwrap_or(defaults.table_axis_insert_column_right),
            table_header_row: self.table_header_row.unwrap_or(defaults.table_header_row),
            table_insert_title: self
                .table_insert_title
                .unwrap_or(defaults.table_insert_title),
            table_insert_description: self
                .table_insert_description
                .unwrap_or(defaults.table_insert_description),
            table_insert_body_rows: self
                .table_insert_body_rows
                .unwrap_or(defaults.table_insert_body_rows),
            table_insert_columns: self
                .table_insert_columns
                .unwrap_or(defaults.table_insert_columns),
            table_insert_cancel: self
                .table_insert_cancel
                .unwrap_or(defaults.table_insert_cancel),
            table_insert_confirm: self
                .table_insert_confirm
                .unwrap_or(defaults.table_insert_confirm),
            image_placeholder: self.image_placeholder.unwrap_or(defaults.image_placeholder),
            image_loading_without_alt: self
                .image_loading_without_alt
                .unwrap_or(defaults.image_loading_without_alt),
            image_loading_with_alt_template: self
                .image_loading_with_alt_template
                .unwrap_or(defaults.image_loading_with_alt_template),
            code_language_placeholder: self
                .code_language_placeholder
                .unwrap_or(defaults.code_language_placeholder),
            table_of_contents_empty: self
                .table_of_contents_empty
                .unwrap_or(defaults.table_of_contents_empty),
            status_bar_files: self.status_bar_files.unwrap_or(defaults.status_bar_files),
            status_bar_mode_source: self
                .status_bar_mode_source
                .unwrap_or(defaults.status_bar_mode_source),
            status_bar_mode_rendered: self
                .status_bar_mode_rendered
                .unwrap_or(defaults.status_bar_mode_rendered),
            status_bar_word_count_suffix: self
                .status_bar_word_count_suffix
                .unwrap_or(defaults.status_bar_word_count_suffix),
            preferences_nav_status_bar: self
                .preferences_nav_status_bar
                .unwrap_or(defaults.preferences_nav_status_bar),
            preferences_status_bar_enabled: self
                .preferences_status_bar_enabled
                .unwrap_or(defaults.preferences_status_bar_enabled),
            preferences_status_bar_show_word_count: self
                .preferences_status_bar_show_word_count
                .unwrap_or(defaults.preferences_status_bar_show_word_count),
            preferences_status_bar_show_cursor_position: self
                .preferences_status_bar_show_cursor_position
                .unwrap_or(defaults.preferences_status_bar_show_cursor_position),
            preferences_status_bar_show_sidebar_toggle: self
                .preferences_status_bar_show_sidebar_toggle
                .unwrap_or(defaults.preferences_status_bar_show_sidebar_toggle),
            preferences_status_bar_show_mode_switch: self
                .preferences_status_bar_show_mode_switch
                .unwrap_or(defaults.preferences_status_bar_show_mode_switch),
        }
    }
}

impl<'de> Deserialize<'de> for I18nStrings {
    /// Deserializes a partial string object using English for absent entries.
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = I18nStringsDe::deserialize(deserializer)?;
        Ok(raw.into_strings(I18nStrings::en_us()))
    }
}

impl I18nStrings {
    /// Built-in Simplified Chinese UI strings.
    pub fn zh_cn() -> Self {
        let mut strings = Self {
            dirty_title_marker: "\u{00B7}".into(),
            unsaved_changes_title: "不保存并关闭？".into(),
            unsaved_changes_message: "此文档有未保存的更改。关闭前保存可避免丢失最新编辑。".into(),
            unsaved_changes_save_and_close: "保存并关闭".into(),
            unsaved_changes_discard_and_close: "放弃并关闭".into(),
            unsaved_changes_cancel: "继续编辑".into(),
            drop_replace_title: "替换当前文档？".into(),
            drop_replace_message: "当前文档有未保存的更改。替换前保存可避免丢失最新编辑。".into(),
            drop_replace_save_and_replace: "保存并替换".into(),
            drop_replace_discard_and_replace: "直接替换".into(),
            drop_replace_cancel: "取消".into(),
            drop_no_markdown_file_message:
                "请拖入 Markdown 文件（.md 或 .markdown）以在当前窗口打开。".into(),
            info_dialog_ok: "确定".into(),
            help_check_updates_title: "检查更新".into(),
            help_check_updates_message: "正在检查 Velin 的最新版本...".into(),
            update_available_title: "发现新版本".into(),
            update_available_message_template:
                "当前版本：{current}\n最新版本：{latest}\n是否前往 GitHub Releases 下载？".into(),
            update_up_to_date_title: "已是最新版本".into(),
            update_up_to_date_message_template: "当前版本：{current}\n远程版本：{latest}".into(),
            update_failed_title: "更新失败".into(),
            update_failed_message_template: "无法完成更新：{error}".into(),
            update_open_release: "前往下载".into(),
            update_later: "稍后".into(),
            help_about_title: "关于 Velin".into(),
            help_about_message: "由 Malte Zilinski 开发维护".into(),
            help_about_github_label: "GitHub".into(),
            help_about_star_message: "如果本项目对您有帮助，那不妨给本项目一颗 Star⭐，十分感谢！"
                .into(),
            menu_file: "文件".into(),
            menu_export: "导出".into(),
            menu_language: "语言".into(),
            menu_theme: "主题".into(),
            menu_workspace: "工作区".into(),
            menu_help: "帮助".into(),
            menu_add_language_config: "添加语言配置".into(),
            menu_add_theme_config: "添加主题配置".into(),
            menu_new_window: "新建窗口".into(),
            menu_close_window: "关闭窗口".into(),
            menu_new_tab: "新建标签页".into(),
            menu_close_tab: "关闭标签页".into(),
            tab_untitled: "未命名".into(),
            menu_open_file: "打开文件".into(),
            menu_open_recent_file: "打开最近文件".into(),
            menu_preferences: "偏好设置".into(),
            menu_no_recent_files: "无最近文件".into(),
            menu_save: "保存".into(),
            menu_save_as: "另存为".into(),
            menu_quit: "退出".into(),
            menu_export_html: "HTML".into(),
            menu_export_pdf: "PDF".into(),
            menu_check_updates: "检查更新".into(),
            menu_about: "关于".into(),
            menu_install_cli_tool: "安装CLI命令".into(),
            menu_uninstall_cli_tool: "卸载CLI命令".into(),
            menu_toggle_workspace: "切换工作区".into(),
            menu_view: "视图".into(),
            menu_auto_pair: "自动配对括号和引号".into(),
            menu_focus_mode: "专注模式".into(),
            menu_typewriter_mode: "打字机模式".into(),
            menu_read_only: "只读模式".into(),
            status_read_only: "只读".into(),
            menu_spellcheck: "拼写检查".into(),
            menu_spellcheck_language: "拼写检查语言".into(),
            context_spelling_add: "添加到词典".into(),
            context_spelling_ignore: "忽略".into(),
            context_spelling_no_suggestions: "无建议".into(),
            spelling_download_failed_title: "词典下载失败".into(),
            quick_open_placeholder: "转到文件…".into(),
            help_about_origin: "基于 manyougz 及贡献者开发的 Velotype，Apache 2.0 许可证".into(),
            menu_quick_start: "快速入门".into(),
            menu_markdown_reference: "Markdown 参考".into(),
            menu_keyboard_shortcuts: "键盘快捷键".into(),
            menu_open_theme_folder: "打开主题文件夹".into(),
            menu_toolbar: "工具栏".into(),
            workspace_tab_articles: "文章".into(),
            workspace_articles_loading: "正在读取文档…".into(),
            workspace_tab_links: "链接".into(),
            workspace_links_loading: "正在读取链接…".into(),
            workspace_backlinks_heading: "链接到此文档".into(),
            workspace_backlinks_empty: "没有其他文档链接到此文档。".into(),
            link_rewrite_title: "更新链接？".into(),
            link_rewrite_message: "{files} 个文档中的 {links} 个链接指向“{name}”。要将它们更新到新位置吗？".into(),
            link_rewrite_cloud_skipped: "{count} 个文档仅存储在云端，尚未下载，其中的链接未被检查。".into(),
            link_rewrite_button: "更新".into(),
            workspace_tags_document: "此文档的标签".into(),
            workspace_tags_all: "所有标签".into(),
            workspace_outgoing_heading: "链接到".into(),
            workspace_outgoing_missing: "不存在".into(),
            workspace_mentions_heading: "未链接的提及".into(),
            workspace_menu_open_in_new_window: "在新窗口中打开".into(),
            context_menu_search_web: "用 Google 搜索“{text}”".into(),
            menu_copy_image: "复制图片".into(),
            menu_set_image_root: "设置图片根目录…".into(),
            menu_insert_image: "插入图片…".into(),
            menu_reveal_image_file: "打开图片位置".into(),
            menu_zoom_image: "缩放图片".into(),
            menu_toggle_image_syntax: "切换 Markdown/HTML 语法".into(),
            menu_copy_image_to: "复制图片到…".into(),
            menu_move_image_to: "移动图片到…".into(),
            menu_delete_image_file: "删除图片文件".into(),
            image_menu_no_image: "请先将光标放在图片中。".into(),
            image_menu_no_local_image: "此操作仅适用于存储在本机上的图片文件。".into(),
            image_delete_confirm: "将“{file}”移到回收站并从文档中删除该图片？".into(),
            image_delete_button: "移到回收站".into(),
            menu_move_document: "移动到…".into(),
            menu_properties: "属性".into(),
            move_failed_title: "无法移动文件".into(),
            properties_path: "路径".into(),
            properties_size: "大小".into(),
            properties_created: "创建时间".into(),
            properties_modified: "修改时间".into(),
            properties_words: "字数".into(),
            properties_characters: "字符数".into(),
            properties_lines: "行数".into(),
            properties_encoding: "编码".into(),
            properties_not_saved: "尚未保存".into(),
            menu_export_again: "使用上次设置导出".into(),
            menu_export_html_plain: "HTML（无样式）".into(),
            export_again_nothing: "此文档尚未导出。请先从“导出”菜单导出一次，之后 Ctrl+Shift+E 会重复该导出。".into(),
            menu_autosave: "自动保存".into(),
            menu_show_backups: "显示备份".into(),
            backups_none: "此文件还没有备份。Velin 会在保存覆盖文件之前复制一份（每 10 分钟最多一次，保留最近 20 份）。".into(),
            menu_source_mode: "源代码模式".into(),
            menu_image: "图片".into(),
            menu_upload_image: "上传图片".into(),
            menu_upload_all_images: "上传所有本地图片".into(),
            image_upload_failed_title: "图片上传失败".into(),
            image_upload_no_command: "尚未设置上传命令。请在 偏好设置 → 图片 中填写，例如 \"picgo upload\"。".into(),
            image_upload_nothing: "没有可上传的本地图片。".into(),
            preferences_image_paste_upload: "使用上传命令上传".into(),
            preferences_image_upload_command: "上传命令".into(),
            preferences_image_upload_help: "以图片文件作为参数运行，并须在最后几行为每张图片输出一个 URL，例如 PicGo（\"picgo upload\"）或自定义脚本。".into(),
            menu_print: "打印…".into(),
            menu_import: "导入…".into(),
            pandoc_missing_title: "未安装 Pandoc".into(),
            pandoc_missing_message: "导出为 Word、OpenDocument、LaTeX 等格式以及导入文档需要 Pandoc。请从 pandoc.org 安装后重试。".into(),
            pandoc_open_download_page: "打开下载页面".into(),
            menu_emoji_picker: "表情与符号…".into(),
            emoji_search_placeholder: "搜索表情（名称或 :短代码:）".into(),
            emoji_no_results: "未找到表情".into(),
            menu_smart_punctuation: "智能标点".into(),
            menu_smart_quotes: "智能引号".into(),
            menu_smart_dashes: "智能破折号".into(),
            menu_line_endings: "换行符".into(),
            menu_line_ending_crlf: "Windows (CRLF)".into(),
            menu_line_ending_lf: "Unix (LF)".into(),
            menu_final_newline: "保存时在末尾插入换行".into(),
            menu_status_bar: "状态栏".into(),
            menu_toggle_full_screen: "切换全屏".into(),
            menu_always_on_top: "保持窗口在最前端".into(),
            menu_actual_size: "实际大小".into(),
            menu_zoom_in: "放大".into(),
            menu_zoom_out: "缩小".into(),
            menu_selection: "选择".into(),
            menu_select_line: "选中当前行/句".into(),
            menu_select_styled_scope: "选中当前格式文本".into(),
            menu_select_word: "选中当前词".into(),
            menu_select_block: "选中当前段落/块".into(),
            menu_jump_to_selection: "跳转到所选内容".into(),
            menu_delete: "删除".into(),
            menu_delete_word: "删除当前词".into(),
            menu_delete_line: "删除当前行/句".into(),
            menu_delete_styled_scope: "删除当前格式文本".into(),
            menu_delete_block: "删除当前段落/块".into(),
            workspace_menu_open: "打开".into(),
            workspace_menu_new_file: "新建文件".into(),
            workspace_menu_new_folder: "新建文件夹".into(),
            workspace_menu_rename: "重命名…".into(),
            workspace_menu_delete: "移到废纸篓".into(),
            workspace_menu_copy_path: "复制路径".into(),
            menu_reveal_in_file_manager: "在文件管理器中显示".into(),
            menu_reveal_in_sidebar: "在侧边栏中显示".into(),
            menu_reload_from_disk: "从磁盘重新加载".into(),
            menu_save_all: "全部保存".into(),
            menu_reopen_closed_tab: "重新打开关闭的标签页".into(),
            menu_clear_recent: "清除列表".into(),
            menu_delete_file: "将文件移到废纸篓…".into(),
            workspace_name_invalid: "名称无效。".into(),
            workspace_name_exists: "已存在同名文件或文件夹。".into(),
            workspace_default_file_name: "未命名".into(),
            workspace_default_folder_name: "新建文件夹".into(),
            workspace_delete_confirm_message: "将“{name}”移到废纸篓？".into(),
            workspace_delete_dirty_message: "“{name}”已打开且有未保存的更改。请先保存或关闭。".into(),
            file_operation_failed_title: "文件操作失败".into(),
            reload_confirm_message: "放弃未保存的更改并从磁盘重新加载“{name}”？".into(),
            reload_confirm_button: "重新加载".into(),
            menu_edit: "编辑".into(),
            menu_copy_as_plain_text: "复制为纯文本".into(),
            menu_copy_as_html: "复制为 HTML".into(),
            menu_paste_as_plain_text: "粘贴为纯文本".into(),
            menu_paragraph: "段落".into(),
            menu_format: "格式".into(),
            menu_heading_increase: "提升标题级别".into(),
            menu_heading_decrease: "降低标题级别".into(),
            menu_insert_table: "表格…".into(),
            menu_code_block: "代码块".into(),
            menu_math_block: "公式块".into(),
            menu_quote: "引用".into(),
            menu_ordered_list: "有序列表".into(),
            menu_bullet_list: "无序列表".into(),
            menu_task_list: "任务列表".into(),
            menu_task_status: "切换任务状态".into(),
            menu_callout: "提示块".into(),
            menu_callout_note: "注释".into(),
            menu_callout_tip: "提示".into(),
            menu_callout_important: "重要".into(),
            menu_callout_warning: "警告".into(),
            menu_callout_caution: "注意".into(),
            menu_link_reference: "链接引用".into(),
            menu_footnote: "脚注".into(),
            menu_horizontal_rule: "水平分割线".into(),
            menu_table_of_contents: "目录".into(),
            menu_front_matter: "YAML Front Matter".into(),
            menu_strikethrough: "删除线".into(),
            menu_highlight: "高亮".into(),
            menu_superscript: "上标".into(),
            menu_subscript: "下标".into(),
            menu_inline_math: "行内公式".into(),
            menu_comment: "注释".into(),
            menu_link: "超链接".into(),
            menu_clear_format: "清除样式".into(),
            menu_open_folder: "打开文件夹…".into(),
            menu_daily_note: "今日笔记".into(),
            graph_empty: "没有笔记".into(),
            graph_all: "全部笔记".into(),
            graph_local: "当前笔记".into(),
            graph_title: "关系图".into(),
            graph_filter_placeholder: "筛选 (tag:#x, path:y)".into(),
            graph_orphans: "无链接笔记".into(),
            graph_colors_none: "颜色：无".into(),
            graph_colors_folder: "颜色：文件夹".into(),
            graph_colors_tag: "颜色：标签".into(),
            query_truncated: "另有 {count} 条未显示".into(),
            query_file_column: "文件".into(),
            query_no_results: "没有匹配的笔记".into(),
            query_error: "查询错误".into(),
            query_loading: "正在读取笔记…".into(),
            template_empty: "{folder} 中没有模板".into(),
            template_placeholder: "搜索模板".into(),
            menu_insert_template: "插入模板…".into(),
            menu_close_folder: "关闭文件夹".into(),
            open_folder_prompt: "打开文件夹".into(),
            workspace_search_placeholder: "在文件夹中搜索…".into(),
            workspace_search_no_results: "此文件夹中没有匹配项".into(),
            workspace_replace_placeholder: "在文件中替换".into(),
            workspace_search_whole_word: "全字匹配 (Alt+W)".into(),
            workspace_search_regex: "使用正则表达式 (Alt+R)".into(),
            workspace_search_match_case: "区分大小写 (Alt+C)".into(),
            workspace_search_toggle_replace: "切换替换".into(),
            workspace_search_summary: "{files} 个文件中有 {matches} 处匹配".into(),
            workspace_search_truncated: "仅列出前 {shown} 行".into(),
            workspace_search_invalid_regex: "无效的正则表达式".into(),
            workspace_replace_title: "在文件中替换".into(),
            workspace_replace_confirm_message: "将 {files} 个文件中的 {matches} 处匹配替换为“{replacement}”？文件会立即保存，且无法撤销。".into(),
            workspace_replace_confirm_button: "全部替换".into(),
            workspace_replace_done_message: "已替换 {files} 个文件中的 {matches} 处匹配。".into(),
            workspace_replace_skipped: "以下文件有未保存的更改，已跳过：".into(),
            workspace_replace_failed: "无法写入：".into(),
            link_rewrite_changed_meanwhile: "检查后已被更改，未改动：".into(),
            preferences_shortcut_quick_open: "快速打开".into(),
            preferences_shortcut_search_workspace: "在文件夹中搜索".into(),
            open_markdown_files_prompt: "打开 Markdown 文件".into(),
            add_language_config_prompt: "选择语言配置文件".into(),
            add_theme_config_prompt: "选择主题配置文件".into(),
            open_failed_title: "打开失败".into(),
            export_succeeded_title: "导出完成".into(),
            export_succeeded_message_template: "文档已保存到：\n{path}".into(),
            export_open_file: "打开".into(),
            export_close: "关闭".into(),
            export_pdf_browser_missing_title: "PDF 导出需要浏览器".into(),
            export_pdf_browser_missing_message: "Velin 使用 Google Chrome、Microsoft Edge 或 Chromium 生成 PDF，但未找到其中任何一个。\n\n请安装其中一个浏览器，或将 CHROME 环境变量设置为浏览器可执行文件的路径，然后重试。你也可以改为将文档导出为 HTML。".into(),
            export_as_html_instead: "导出为 HTML".into(),
            export_cancel: "取消".into(),
            preferences_nav_export: "导出".into(),
            preferences_pdf_paper_size: "PDF 纸张大小".into(),
            preferences_pdf_orientation: "方向".into(),
            preferences_pdf_orientation_portrait: "纵向".into(),
            preferences_pdf_orientation_landscape: "横向".into(),
            preferences_pdf_margin: "页边距".into(),
            preferences_pdf_page_numbers: "在页脚显示页码".into(),
            recent_file_missing_title: "最近文件不存在".into(),
            recent_file_missing_message_template: "此最近文件已经不存在，已从记录中移除：\n{path}"
                .into(),
            save_failed_title: "保存失败".into(),
            export_failed_title: "导出失败".into(),
            config_import_failed_title: "配置导入失败".into(),
            preferences_window_title: "偏好设置".into(),
            preferences_nav_file: "文件".into(),
            preferences_nav_theme: "主题".into(),
            preferences_nav_shortcuts: "快捷键".into(),
            preferences_startup_option: "启动选项".into(),
            preferences_startup_new_file: "新 md 文件".into(),
            preferences_startup_last_opened_file: "上一次打开的 md 文件".into(),
            preferences_local_theme: "本地主题".into(),
            preferences_font_body: "正文字体".into(),
            preferences_font_code: "代码字体".into(),
            preferences_font_ui: "界面字体".into(),
            preferences_font_help: "输入以逗号分隔的已安装字体族；支持引号，保存后生效。".into(),
            preferences_font_unavailable_template: "未找到可用字体，已回退至系统默认字体。".into(),
            preferences_font_error_empty: "请至少输入一种字体。".into(),
            preferences_font_error_unterminated_quote: "字体名称中的引号未闭合。".into(),
            preferences_save: "保存".into(),
            preferences_cancel: "取消".into(),
            preferences_save_failed_title: "保存偏好设置失败".into(),
            preferences_shortcuts_group_file: "文件".into(),
            preferences_shortcuts_group_edit: "编辑".into(),
            preferences_shortcuts_group_navigation: "移动与选择".into(),
            preferences_shortcuts_group_formatting: "格式化".into(),
            preferences_shortcuts_group_block: "块操作".into(),
            preferences_shortcuts_group_other: "其他".into(),
            preferences_shortcut_record: "录制".into(),
            preferences_shortcut_reset: "重置".into(),
            preferences_shortcut_recording: "按下快捷键...".into(),
            preferences_shortcut_conflict_template: "该快捷键已被“{command}”使用".into(),
            preferences_shortcut_invalid_template: "无法使用快捷键“{shortcut}”".into(),
            preferences_shortcut_newline: "换行".into(),
            preferences_shortcut_delete_back: "向前删除".into(),
            preferences_shortcut_delete: "向后删除".into(),
            preferences_shortcut_word_delete_back: "向前删除单词".into(),
            preferences_shortcut_word_delete_forward: "向后删除单词".into(),
            preferences_shortcut_focus_prev: "上移".into(),
            preferences_shortcut_focus_next: "下移".into(),
            preferences_shortcut_move_left: "光标左移".into(),
            preferences_shortcut_move_right: "光标右移".into(),
            preferences_shortcut_word_move_left: "按词左移".into(),
            preferences_shortcut_word_move_right: "按词右移".into(),
            preferences_shortcut_home: "行首".into(),
            preferences_shortcut_end: "行尾".into(),
            preferences_shortcut_block_up: "上一块开头".into(),
            preferences_shortcut_block_down: "下一块开头".into(),
            preferences_shortcut_page_up: "上翻一页".into(),
            preferences_shortcut_page_down: "下翻一页".into(),
            preferences_shortcut_jump_to_top: "跳至开头".into(),
            preferences_shortcut_jump_to_bottom: "跳至末尾".into(),
            preferences_shortcut_select_left: "向左选择".into(),
            preferences_shortcut_select_right: "向右选择".into(),
            preferences_shortcut_word_select_left: "向左选择单词".into(),
            preferences_shortcut_word_select_right: "向右选择单词".into(),
            preferences_shortcut_select_home: "选择到行首".into(),
            preferences_shortcut_select_end: "选择到行尾".into(),
            preferences_shortcut_select_all: "全选".into(),
            preferences_shortcut_copy: "复制".into(),
            preferences_shortcut_cut: "剪切".into(),
            preferences_shortcut_paste: "粘贴".into(),
            preferences_shortcut_undo: "撤销".into(),
            preferences_shortcut_redo: "重做".into(),
            preferences_shortcut_bold_selection: "加粗".into(),
            preferences_shortcut_italic_selection: "斜体".into(),
            preferences_shortcut_underline_selection: "下划线".into(),
            preferences_shortcut_code_selection: "行内代码".into(),
            preferences_shortcut_indent_block: "缩进块".into(),
            preferences_shortcut_outdent_block: "取消缩进块".into(),
            preferences_shortcut_exit_code_block: "退出代码块".into(),
            preferences_shortcut_save_document: "保存文档".into(),
            preferences_shortcut_save_document_as: "另存为".into(),
            preferences_shortcut_new_window: "新建窗口".into(),
            preferences_shortcut_open_file: "打开文件".into(),
            preferences_shortcut_quit_application: "退出应用".into(),
            preferences_shortcut_close_window: "关闭窗口".into(),
            preferences_shortcut_dismiss_transient_ui: "关闭临时界面".into(),
            preferences_shortcut_toggle_view_mode: "切换视图模式".into(),
            preferences_shortcut_find: "查找".into(),
            preferences_shortcut_find_replace: "查找和替换".into(),
            preferences_shortcut_find_next: "查找下一个".into(),
            preferences_shortcut_find_previous: "查找上一个".into(),
            find_placeholder: "查找".into(),
            find_replace_placeholder: "替换".into(),
            find_replace_one: "替换".into(),
            find_replace_all: "全部替换".into(),
            find_no_results: "无结果".into(),
            find_match_count: "第 {current} 项，共 {total} 项".into(),
            context_menu_image_zoom: "缩放 {percent}%".into(),
            find_match_case: "区分大小写".into(),
            preferences_shortcut_toggle_workspace: "切换工作区".into(),
            preferences_shortcut_set_paragraph: "段落".into(),
            preferences_shortcut_set_heading: "{level} 级标题".into(),
            preferences_shortcut_new_tab: "新建标签页".into(),
            preferences_shortcut_close_tab: "关闭标签页".into(),
            preferences_shortcut_next_tab: "下一个标签页".into(),
            preferences_shortcut_prev_tab: "上一个标签页".into(),
            workspace_tab_files: "文件".into(),
            workspace_tab_outline: "大纲".into(),
            menu_follow_system_appearance: "跟随系统外观".into(),
            workspace_no_file_title: "未打开 Markdown 文件".into(),
            workspace_no_file_message: "打开或保存一个 .md 文件后，工作区会使用该文件所在目录。"
                .into(),
            workspace_empty_files: "没有可显示的 Markdown 文件".into(),
            workspace_loading_files: "正在读取文件夹…".into(),
            workspace_tree_truncated: "文件夹过大：未显示全部文件。请打开较小的文件夹以查看全部。".into(),
            open_not_text_message: "“{file}”不是文本或 Markdown 文件，无法打开。Word、OpenDocument、RTF 和 EPUB 文件可通过 Pandoc 打开（文件 → 导入…）。".into(),
            workspace_empty_outline: "当前文档没有标题".into(),
            workspace_scan_failed_title: "无法读取工作区".into(),
            open_link_title: "打开链接？".into(),
            open_link_open: "打开".into(),
            open_link_cancel: "取消".into(),
            view_mode_source: "源码".into(),
            view_mode_switch_to_source: "切换到源码".into(),
            view_mode_rendered: "渲染".into(),
            view_mode_switch_to_rendered: "切换到渲染".into(),
            context_menu_insert: "插入".into(),
            context_menu_table: "表格".into(),
            table_axis_align_column_left: "左对齐此列".into(),
            table_axis_align_columns_left: "左对齐所选列".into(),
            table_axis_align_column_center: "居中此列".into(),
            table_axis_align_columns_center: "居中所选列".into(),
            table_axis_align_column_right: "右对齐此列".into(),
            table_axis_align_columns_right: "右对齐所选列".into(),
            table_axis_move_column_left: "向左移动此列".into(),
            table_axis_move_columns_left: "向左移动所选列".into(),
            table_axis_move_column_right: "向右移动此列".into(),
            table_axis_move_columns_right: "向右移动所选列".into(),
            table_axis_delete_column: "删除此列".into(),
            table_axis_delete_columns: "删除所选列".into(),
            table_axis_move_row_up: "向上移动此行".into(),
            table_axis_move_rows_up: "向上移动所选行".into(),
            table_axis_move_row_down: "向下移动此行".into(),
            table_axis_move_rows_down: "向下移动所选行".into(),
            table_axis_delete_row: "删除此行".into(),
            table_axis_delete_rows: "删除所选行".into(),
            table_axis_insert_row_above: "在上方插入行".into(),
            table_axis_insert_row_below: "在下方插入行".into(),
            table_axis_insert_column_left: "在左侧插入列".into(),
            table_axis_insert_column_right: "在右侧插入列".into(),
            table_header_row: "标题行".into(),
            table_insert_title: "插入表格".into(),
            table_insert_description: "创建 1 个表头行，并配置正文行数与列数。".into(),
            table_insert_body_rows: "正文行数".into(),
            table_insert_columns: "列数".into(),
            table_insert_cancel: "取消".into(),
            table_insert_confirm: "插入".into(),
            image_placeholder: "图片".into(),
            image_loading_without_alt: "正在加载图片...".into(),
            image_loading_with_alt_template: "正在加载 {alt}".into(),
            code_language_placeholder: "语言".into(),
            table_of_contents_empty: "目录：文档中还没有标题".into(),
            status_bar_files: "侧边栏".into(),
            status_bar_mode_source: "源码".into(),
            status_bar_mode_rendered: "渲染".into(),
            status_bar_word_count_suffix: "字".into(),
            ..Self::en_us()
        };
        strings.image_paste_failed_title = "图片粘贴失败".into();
        strings.update_downloading = "正在下载并验证 Velin {version}...".into();
        strings.update_ready_message = "Velin {version} 已下载并验证，可以安装并重启。".into();
        strings.update_restart = "更新并重启".into();
        strings.update_status_ready = "更新至 {version} 并重启".into();
        strings.update_save_first_message =
            "请先保存此窗口的修改，再次点击“更新并重启”。保存后窗口会保持打开。".into();
        strings.preferences_nav_settings = "设置".into();
        strings.preferences_file_associations = "Markdown 文件关联（.md）".into();
        strings.preferences_associate_formats = "关联格式".into();
        strings.preferences_file_associations_checking = "正在检查文件关联...".into();
        strings.preferences_file_associations_associated = "已关联到 Velin。".into();
        strings.preferences_file_associations_pending =
            "请在系统默认应用设置中确认选择 Velin。".into();
        strings.preferences_file_associations_failed = "无法检查或更新文件关联：{error}".into();
        strings.preferences_updates_auto_download = "自动下载更新".into();
        strings.preferences_updates_auto_download_hint = "启动时自动检查并下载最新正式版".into();
        strings.image_paste_picgo_failed_title = "PicGo 上传失败".into();
        strings.image_paste_picgo_fallback_message = "已按上次的本地图片策略插入本批图片。".into();
        strings.image_paste_picgo_waiting = "等待图床链接返回...".into();
        strings.preferences_nav_image = "图像".into();
        strings.preferences_nav_status_bar = "状态栏".into();
        strings.preferences_status_bar_enabled = "显示状态栏".into();
        strings.preferences_status_bar_show_word_count = "字数统计".into();
        strings.preferences_status_bar_show_cursor_position = "光标位置".into();
        strings.preferences_status_bar_show_sidebar_toggle = "侧边栏".into();
        strings.preferences_status_bar_show_mode_switch = "模式切换".into();
        strings.preferences_image_insert_behavior = "插入图片时...".into();
        strings.preferences_image_paste_none = "无特殊操作".into();
        strings.preferences_image_paste_copy_to_document_folder = "复制图片到 ./ 文件夹".into();
        strings.preferences_image_paste_copy_to_assets_folder = "复制图片到 ./assets 文件夹".into();
        strings.preferences_image_paste_copy_to_named_assets_folder =
            "复制图片到 ./${filename}.assets 文件夹".into();
        strings.preferences_image_paste_picgo = "使用 PicGo".into();
        strings.preferences_picgo_server_url = "PicGo Server 地址".into();
        strings.preferences_picgo_checking = "正在检查 PicGo Server...".into();
        strings.preferences_picgo_available = "PicGo Server 可用".into();
        strings.preferences_picgo_legacy = "本地服务可连接；粘贴时将验证上传接口".into();
        strings.preferences_picgo_unavailable =
            "PicGo Server 不可用；粘贴时将使用上次的本地策略".into();
        strings
    }

    /// Built-in English UI strings.
    pub fn en_us() -> Self {
        Self {
            dirty_title_marker: "\u{00B7}".into(),
            unsaved_changes_title: "Close without saving?".into(),
            unsaved_changes_message:
                "This document has unsaved changes. Save before closing to avoid losing your latest edits."
                    .into(),
            unsaved_changes_save_and_close: "Save and Close".into(),
            unsaved_changes_discard_and_close: "Discard and Close".into(),
            unsaved_changes_cancel: "Keep Editing".into(),
            drop_replace_title: "Replace current document?".into(),
            drop_replace_message:
                "This document has unsaved changes. Save before replacing it with the dropped file to avoid losing edits."
                    .into(),
            drop_replace_save_and_replace: "Save and Replace".into(),
            drop_replace_discard_and_replace: "Replace Without Saving".into(),
            drop_replace_cancel: "Cancel".into(),
            drop_no_markdown_file_message:
                "Drop a Markdown file (.md or .markdown) to open it in this window.".into(),
            info_dialog_ok: "OK".into(),
            help_check_updates_title: "Check for Updates".into(),
            help_check_updates_message: "Checking the latest Velin version...".into(),
            update_available_title: "Update Available".into(),
            update_available_message_template:
                "Current version: {current}\nLatest version: {latest}\nOpen GitHub Releases to download it?"
                    .into(),
            update_up_to_date_title: "You're Up to Date".into(),
            update_up_to_date_message_template:
                "Current version: {current}\nRemote version: {latest}".into(),
            update_failed_title: "Update Failed".into(),
            update_failed_message_template: "Unable to complete the update: {error}"
                .into(),
            update_open_release: "Open Releases".into(),
            update_later: "Later".into(),
            update_downloading: "Downloading and verifying Velin {version}...".into(),
            update_ready_message: "Velin {version} has been downloaded and verified. Install it and restart now?".into(),
            update_restart: "Update and Restart".into(),
            update_status_ready: "Update to {version} and Restart".into(),
            update_save_first_message: "Save this window's changes, then click Update and Restart again. Saving will keep the window open.".into(),
            preferences_nav_settings: "Settings".into(),
            preferences_file_associations: "Markdown File Association (.md)".into(),
            preferences_associate_formats: "Associate Formats".into(),
            preferences_file_associations_checking: "Checking file associations...".into(),
            preferences_file_associations_associated: "Associated with Velin.".into(),
            preferences_file_associations_pending: "Confirm Velin in your system's default-app settings.".into(),
            preferences_file_associations_failed: "Could not check or update file associations: {error}".into(),
            preferences_updates_auto_download: "Automatically Download Updates".into(),
            preferences_updates_auto_download_hint: "Automatically check for and download the latest stable version on startup.".into(),
            help_about_title: "About Velin".into(),
            help_about_message: "Developed by Malte Zilinski".into(),
            help_about_github_label: "GitHub".into(),
            help_about_star_message:
                "If this project helps you, consider giving it a Star⭐. Thank you!".into(),
            menu_file: "File".into(),
            menu_export: "Export".into(),
            menu_language: "Language".into(),
            menu_theme: "Theme".into(),
            menu_workspace: "Workspace".into(),
            menu_help: "Help".into(),
            menu_add_language_config: "Add Language Config".into(),
            menu_add_theme_config: "Add Theme Config".into(),
            menu_new_window: "New Window".into(),
            menu_close_window: "Close Window".into(),
            menu_new_tab: "New Tab".into(),
            menu_close_tab: "Close Tab".into(),
            tab_untitled: "Untitled".into(),
            menu_open_file: "Open File".into(),
            menu_open_recent_file: "Open Recent File".into(),
            menu_preferences: "Preferences".into(),
            menu_no_recent_files: "No Recent Files".into(),
            menu_save: "Save".into(),
            menu_save_as: "Save As".into(),
            menu_quit: "Quit".into(),
            menu_export_html: "HTML".into(),
            menu_export_pdf: "PDF".into(),
            menu_check_updates: "Check for Updates".into(),
            menu_about: "About".into(),
            menu_install_cli_tool: "Install CLI Command".into(),
            menu_uninstall_cli_tool: "Uninstall CLI Command".into(),
            menu_toggle_workspace: "Toggle Workspace".into(),
            menu_view: "View".into(),
            menu_auto_pair: "Auto-Pair Brackets and Quotes".into(),
            menu_focus_mode: "Focus Mode".into(),
            menu_typewriter_mode: "Typewriter Mode".into(),
            menu_read_only: "Read-Only Mode".into(),
            status_read_only: "Read-only".into(),
            menu_spellcheck: "Spell Check".into(),
            menu_spellcheck_language: "Spelling Language".into(),
            context_spelling_add: "Add to Dictionary".into(),
            context_spelling_ignore: "Ignore".into(),
            context_spelling_no_suggestions: "No Suggestions".into(),
            spelling_download_failed_title: "Dictionary Download Failed".into(),
            quick_open_placeholder: "Go to file…".into(),
            help_about_origin: "Based on Velotype by manyougz and contributors, Apache License 2.0".into(),
            menu_quick_start: "Quick Start".into(),
            menu_markdown_reference: "Markdown Reference".into(),
            menu_keyboard_shortcuts: "Keyboard Shortcuts".into(),
            menu_open_theme_folder: "Open Theme Folder".into(),
            menu_toolbar: "Toolbar".into(),
            workspace_tab_articles: "Articles".into(),
            workspace_articles_loading: "Reading documents…".into(),
            workspace_tab_links: "Links".into(),
            workspace_links_loading: "Reading links…".into(),
            workspace_backlinks_heading: "Linked from".into(),
            workspace_backlinks_empty: "No other document links here.".into(),
            link_rewrite_title: "Update Links?".into(),
            link_rewrite_message: "{links} links in {files} documents point to “{name}”. Update them to the new location?".into(),
            link_rewrite_cloud_skipped: "{count} documents are only in the cloud and could not be downloaded; links in them were not checked.".into(),
            link_rewrite_button: "Update".into(),
            workspace_tags_document: "Tags of This Document".into(),
            workspace_tags_all: "All Tags".into(),
            workspace_outgoing_heading: "Links To".into(),
            workspace_outgoing_missing: "missing".into(),
            workspace_mentions_heading: "Unlinked Mentions".into(),
            workspace_menu_open_in_new_window: "Open in New Window".into(),
            context_menu_search_web: "Search Google for \"{text}\"".into(),
            menu_copy_image: "Copy Image".into(),
            menu_set_image_root: "Set Image Root Folder…".into(),
            menu_insert_image: "Insert Image…".into(),
            menu_reveal_image_file: "Open Image Location".into(),
            menu_zoom_image: "Zoom Image".into(),
            menu_toggle_image_syntax: "Switch Markdown/HTML Syntax".into(),
            menu_copy_image_to: "Copy Image to…".into(),
            menu_move_image_to: "Move Image to…".into(),
            menu_delete_image_file: "Delete Image File".into(),
            image_menu_no_image: "Place the cursor in an image first.".into(),
            image_menu_no_local_image: "This works only for an image stored as a file on this computer.".into(),
            image_delete_confirm: "Move \"{file}\" to the trash and remove the image from the document?".into(),
            image_delete_button: "Move to Trash".into(),
            menu_move_document: "Move To…".into(),
            menu_properties: "Properties".into(),
            move_failed_title: "Could not move the file".into(),
            properties_path: "Path".into(),
            properties_size: "Size".into(),
            properties_created: "Created".into(),
            properties_modified: "Modified".into(),
            properties_words: "Words".into(),
            properties_characters: "Characters".into(),
            properties_lines: "Lines".into(),
            properties_encoding: "Encoding".into(),
            properties_not_saved: "Not saved yet".into(),
            menu_export_again: "Export with Previous Settings".into(),
            menu_export_html_plain: "HTML (without Styles)".into(),
            export_again_nothing: "This document has not been exported yet. Export it once from the Export menu; afterwards Ctrl+Shift+E repeats that export.".into(),
            menu_autosave: "Auto Save".into(),
            menu_show_backups: "Show Backups".into(),
            backups_none: "There are no backups of this file yet. Velin copies a file before a save overwrites it (at most once every 10 minutes, the last 20 copies are kept).".into(),
            menu_source_mode: "Source Code Mode".into(),
            menu_image: "Image".into(),
            menu_upload_image: "Upload Image".into(),
            menu_upload_all_images: "Upload All Local Images".into(),
            image_upload_failed_title: "Image upload failed".into(),
            image_upload_no_command: "No upload command is set. Enter one under Preferences → Image, for example \"picgo upload\".".into(),
            image_upload_nothing: "There is no local image to upload.".into(),
            preferences_image_paste_upload: "Upload with the upload command".into(),
            preferences_image_upload_command: "Upload command".into(),
            preferences_image_upload_help: "Runs with the image files as arguments and must print one URL per image in its last lines, like PicGo (\"picgo upload\") or a custom script.".into(),
            menu_print: "Print…".into(),
            menu_import: "Import…".into(),
            pandoc_missing_title: "Pandoc is not installed".into(),
            pandoc_missing_message: "Exporting to Word, OpenDocument, LaTeX and other formats and importing documents needs Pandoc. Install it from pandoc.org, then try again.".into(),
            pandoc_open_download_page: "Open Download Page".into(),
            menu_emoji_picker: "Emoji & Symbols…".into(),
            emoji_search_placeholder: "Search emoji (name or :shortcode:)".into(),
            emoji_no_results: "No emoji found".into(),
            menu_smart_punctuation: "Smart Punctuation".into(),
            menu_smart_quotes: "Smart Quotes".into(),
            menu_smart_dashes: "Smart Dashes".into(),
            menu_line_endings: "Line Endings".into(),
            menu_line_ending_crlf: "Windows (CRLF)".into(),
            menu_line_ending_lf: "Unix (LF)".into(),
            menu_final_newline: "Insert Final Newline on Save".into(),
            menu_status_bar: "Status Bar".into(),
            menu_toggle_full_screen: "Toggle Fullscreen".into(),
            menu_always_on_top: "Always on Top".into(),
            menu_actual_size: "Actual Size".into(),
            menu_zoom_in: "Zoom In".into(),
            menu_zoom_out: "Zoom Out".into(),
            menu_selection: "Selection".into(),
            menu_select_line: "Select Line/Sentence".into(),
            menu_select_styled_scope: "Select Styled Scope".into(),
            menu_select_word: "Select Word".into(),
            menu_select_block: "Select Paragraph/Block".into(),
            menu_jump_to_selection: "Jump to Selection".into(),
            menu_delete: "Delete".into(),
            menu_delete_word: "Delete Word".into(),
            menu_delete_line: "Delete Line/Sentence".into(),
            menu_delete_styled_scope: "Delete Styled Scope".into(),
            menu_delete_block: "Delete Paragraph/Block".into(),
            workspace_menu_open: "Open".into(),
            workspace_menu_new_file: "New File".into(),
            workspace_menu_new_folder: "New Folder".into(),
            workspace_menu_rename: "Rename…".into(),
            workspace_menu_delete: "Move to Trash".into(),
            workspace_menu_copy_path: "Copy Path".into(),
            menu_reveal_in_file_manager: "Show in File Manager".into(),
            menu_reveal_in_sidebar: "Reveal in Sidebar".into(),
            menu_reload_from_disk: "Reload from Disk".into(),
            menu_save_all: "Save All".into(),
            menu_reopen_closed_tab: "Reopen Closed Tab".into(),
            menu_clear_recent: "Clear Items".into(),
            menu_delete_file: "Move File to Trash…".into(),
            workspace_name_invalid: "This name is not valid.".into(),
            workspace_name_exists: "A file or folder with this name already exists.".into(),
            workspace_default_file_name: "Untitled".into(),
            workspace_default_folder_name: "New Folder".into(),
            workspace_delete_confirm_message: "Move “{name}” to the trash?".into(),
            workspace_delete_dirty_message: "“{name}” is open with unsaved changes. Save or close it first.".into(),
            file_operation_failed_title: "File Operation Failed".into(),
            reload_confirm_message: "Discard unsaved changes and reload “{name}” from disk?".into(),
            reload_confirm_button: "Reload".into(),
            menu_edit: "Edit".into(),
            menu_copy_as_plain_text: "Copy as Plain Text".into(),
            menu_copy_as_html: "Copy as HTML".into(),
            menu_paste_as_plain_text: "Paste as Plain Text".into(),
            menu_paragraph: "Paragraph".into(),
            menu_format: "Format".into(),
            menu_heading_increase: "Increase Heading Level".into(),
            menu_heading_decrease: "Decrease Heading Level".into(),
            menu_insert_table: "Table…".into(),
            menu_code_block: "Code Fences".into(),
            menu_math_block: "Math Block".into(),
            menu_quote: "Quote".into(),
            menu_ordered_list: "Ordered List".into(),
            menu_bullet_list: "Unordered List".into(),
            menu_task_list: "Task List".into(),
            menu_task_status: "Toggle Task Status".into(),
            menu_callout: "Alert".into(),
            menu_callout_note: "Note".into(),
            menu_callout_tip: "Tip".into(),
            menu_callout_important: "Important".into(),
            menu_callout_warning: "Warning".into(),
            menu_callout_caution: "Caution".into(),
            menu_link_reference: "Link Reference".into(),
            menu_footnote: "Footnote".into(),
            menu_horizontal_rule: "Horizontal Line".into(),
            menu_table_of_contents: "Table of Contents".into(),
            menu_front_matter: "YAML Front Matter".into(),
            menu_strikethrough: "Strike".into(),
            menu_highlight: "Highlight".into(),
            menu_superscript: "Superscript".into(),
            menu_subscript: "Subscript".into(),
            menu_inline_math: "Inline Math".into(),
            menu_comment: "Comment".into(),
            menu_link: "Hyperlink".into(),
            menu_clear_format: "Clear Format".into(),
            menu_open_folder: "Open Folder…".into(),
            menu_daily_note: "Today's Note".into(),
            graph_empty: "No notes".into(),
            graph_all: "All Notes".into(),
            graph_local: "Local".into(),
            graph_title: "Graph".into(),
            graph_filter_placeholder: "Filter (tag:#x, path:y)".into(),
            graph_orphans: "Unlinked notes".into(),
            graph_colors_none: "Colours: none".into(),
            graph_colors_folder: "Colours: folder".into(),
            graph_colors_tag: "Colours: tag".into(),
            query_truncated: "{count} more not shown".into(),
            query_file_column: "File".into(),
            query_no_results: "No matching notes".into(),
            query_error: "Query error".into(),
            query_loading: "Reading notes…".into(),
            template_empty: "No templates in {folder}".into(),
            template_placeholder: "Search templates".into(),
            menu_insert_template: "Insert Template…".into(),
            menu_close_folder: "Close Folder".into(),
            open_folder_prompt: "Open Folder".into(),
            workspace_search_placeholder: "Search in folder…".into(),
            workspace_search_no_results: "No matches in this folder".into(),
            workspace_replace_placeholder: "Replace in files".into(),
            workspace_search_whole_word: "Match Whole Word (Alt+W)".into(),
            workspace_search_regex: "Use Regular Expression (Alt+R)".into(),
            workspace_search_match_case: "Match Case (Alt+C)".into(),
            workspace_search_toggle_replace: "Toggle Replace".into(),
            workspace_search_summary: "{matches} matches in {files} files".into(),
            workspace_search_truncated: "only the first {shown} lines are listed".into(),
            workspace_search_invalid_regex: "Invalid regular expression".into(),
            workspace_replace_title: "Replace in Files".into(),
            workspace_replace_confirm_message: "Replace {matches} matches in {files} files with “{replacement}”? The files are saved right away; this cannot be undone.".into(),
            workspace_replace_confirm_button: "Replace All".into(),
            workspace_replace_done_message: "Replaced {matches} matches in {files} files.".into(),
            workspace_replace_skipped: "Skipped because they have unsaved changes:".into(),
            workspace_replace_failed: "Could not be written:".into(),
            link_rewrite_changed_meanwhile: "Changed since they were checked, left alone:".into(),
            preferences_shortcut_quick_open: "Quick Open".into(),
            preferences_shortcut_search_workspace: "Search in Folder".into(),
            open_markdown_files_prompt: "Open Markdown Files".into(),
            add_language_config_prompt: "Choose Language Config".into(),
            add_theme_config_prompt: "Choose Theme Config".into(),
            open_failed_title: "Open Failed".into(),
            export_succeeded_title: "Export Complete".into(),
            export_succeeded_message_template: "The document was saved to:\n{path}".into(),
            export_open_file: "Open".into(),
            export_close: "Close".into(),
            export_pdf_browser_missing_title: "PDF Export Needs a Browser".into(),
            export_pdf_browser_missing_message: "Velin prints PDFs with Google Chrome, Microsoft Edge or Chromium, but none of them was found.\n\nInstall one of these browsers, or set the CHROME environment variable to the path of the browser executable, and try again. You can export the document as HTML instead.".into(),
            export_as_html_instead: "Export as HTML".into(),
            export_cancel: "Cancel".into(),
            preferences_nav_export: "Export".into(),
            preferences_pdf_paper_size: "PDF Paper Size".into(),
            preferences_pdf_orientation: "Orientation".into(),
            preferences_pdf_orientation_portrait: "Portrait".into(),
            preferences_pdf_orientation_landscape: "Landscape".into(),
            preferences_pdf_margin: "Page Margin".into(),
            preferences_pdf_page_numbers: "Page numbers in footer".into(),
            recent_file_missing_title: "Recent File Missing".into(),
            recent_file_missing_message_template:
                "This recent file no longer exists and has been removed:\n{path}".into(),
            save_failed_title: "Save Failed".into(),
            export_failed_title: "Export Failed".into(),
            image_paste_failed_title: "Image Paste Failed".into(),
            image_paste_picgo_failed_title: "PicGo Upload Failed".into(),
            image_paste_picgo_fallback_message: "This paste batch was inserted using the previous local image policy.".into(),
            image_paste_picgo_waiting: "Waiting for image links...".into(),
            config_import_failed_title: "Config Import Failed".into(),
            preferences_window_title: "Preferences".into(),
            preferences_nav_file: "File".into(),
            preferences_nav_theme: "Theme".into(),
            preferences_nav_image: "Image".into(),
            preferences_nav_shortcuts: "Shortcuts".into(),
            preferences_startup_option: "Startup Option".into(),
            preferences_startup_new_file: "New Markdown File".into(),
            preferences_startup_last_opened_file: "Last Opened Markdown File".into(),
            preferences_local_theme: "Local Theme".into(),
            preferences_font_body: "Body font".into(),
            preferences_font_code: "Code font".into(),
            preferences_font_ui: "Interface font".into(),
            preferences_font_help: "Comma-separated installed font families. Quotes are supported; changes apply when saved.".into(),
            preferences_font_unavailable_template: "No selected font is available. Falling back to the system default font.".into(),
            preferences_font_error_empty: "Enter at least one font family.".into(),
            preferences_font_error_unterminated_quote: "A font family has an unterminated quote.".into(),
            preferences_image_insert_behavior: "When inserting images...".into(),
            preferences_image_paste_none: "No special action".into(),
            preferences_image_paste_copy_to_document_folder:
                "Copy image to ./ folder".into(),
            preferences_image_paste_copy_to_assets_folder:
                "Copy image to ./assets folder".into(),
            preferences_image_paste_copy_to_named_assets_folder:
                "Copy image to ./${filename}.assets folder".into(),
            preferences_image_paste_picgo: "Use PicGo".into(),
            preferences_picgo_server_url: "PicGo Server address".into(),
            preferences_picgo_checking: "Checking PicGo Server...".into(),
            preferences_picgo_available: "PicGo Server is available".into(),
            preferences_picgo_legacy: "Local server reachable; upload support will be checked on paste".into(),
            preferences_picgo_unavailable: "PicGo Server unavailable; pastes will use the previous local policy".into(),
            preferences_save: "Save".into(),
            preferences_cancel: "Cancel".into(),
            preferences_save_failed_title: "Save Preferences Failed".into(),
            preferences_shortcuts_group_file: "File".into(),
            preferences_shortcuts_group_edit: "Edit".into(),
            preferences_shortcuts_group_navigation: "Move and Select".into(),
            preferences_shortcuts_group_formatting: "Formatting".into(),
            preferences_shortcuts_group_block: "Block Operations".into(),
            preferences_shortcuts_group_other: "Other".into(),
            preferences_shortcut_record: "Record".into(),
            preferences_shortcut_reset: "Reset".into(),
            preferences_shortcut_recording: "Press shortcut...".into(),
            preferences_shortcut_conflict_template: "This shortcut is already used by {command}"
                .into(),
            preferences_shortcut_invalid_template: "Cannot use shortcut {shortcut}".into(),
            preferences_shortcut_newline: "Newline".into(),
            preferences_shortcut_delete_back: "Delete Backward".into(),
            preferences_shortcut_delete: "Delete Forward".into(),
            preferences_shortcut_word_delete_back: "Word Delete Backward".into(),
            preferences_shortcut_word_delete_forward: "Word Delete Forward".into(),
            preferences_shortcut_focus_prev: "Move Up".into(),
            preferences_shortcut_focus_next: "Move Down".into(),
            preferences_shortcut_move_left: "Move Left".into(),
            preferences_shortcut_move_right: "Move Right".into(),
            preferences_shortcut_word_move_left: "Word Move Left".into(),
            preferences_shortcut_word_move_right: "Word Move Right".into(),
            preferences_shortcut_home: "Line Start".into(),
            preferences_shortcut_end: "Line End".into(),
            preferences_shortcut_block_up: "Block Up".into(),
            preferences_shortcut_block_down: "Block Down".into(),
            preferences_shortcut_page_up: "Page Up".into(),
            preferences_shortcut_page_down: "Page Down".into(),
            preferences_shortcut_jump_to_top: "Jump to Top".into(),
            preferences_shortcut_jump_to_bottom: "Jump to Bottom".into(),
            preferences_shortcut_select_left: "Select Left".into(),
            preferences_shortcut_select_right: "Select Right".into(),
            preferences_shortcut_word_select_left: "Word Select Left".into(),
            preferences_shortcut_word_select_right: "Word Select Right".into(),
            preferences_shortcut_select_home: "Select to Line Start".into(),
            preferences_shortcut_select_end: "Select to Line End".into(),
            preferences_shortcut_select_all: "Select All".into(),
            preferences_shortcut_copy: "Copy".into(),
            preferences_shortcut_cut: "Cut".into(),
            preferences_shortcut_paste: "Paste".into(),
            preferences_shortcut_undo: "Undo".into(),
            preferences_shortcut_redo: "Redo".into(),
            preferences_shortcut_bold_selection: "Bold".into(),
            preferences_shortcut_italic_selection: "Italic".into(),
            preferences_shortcut_underline_selection: "Underline".into(),
            preferences_shortcut_code_selection: "Inline Code".into(),
            preferences_shortcut_indent_block: "Indent Block".into(),
            preferences_shortcut_outdent_block: "Outdent Block".into(),
            preferences_shortcut_exit_code_block: "Exit Code Block".into(),
            preferences_shortcut_save_document: "Save Document".into(),
            preferences_shortcut_save_document_as: "Save Document As".into(),
            preferences_shortcut_new_window: "New Window".into(),
            preferences_shortcut_open_file: "Open File".into(),
            preferences_shortcut_quit_application: "Quit Application".into(),
            preferences_shortcut_close_window: "Close Window".into(),
            preferences_shortcut_dismiss_transient_ui: "Dismiss Temporary UI".into(),
            preferences_shortcut_toggle_view_mode: "Toggle View Mode".into(),
            preferences_shortcut_find: "Find".into(),
            preferences_shortcut_find_replace: "Find and Replace".into(),
            preferences_shortcut_find_next: "Find Next".into(),
            preferences_shortcut_find_previous: "Find Previous".into(),
            find_placeholder: "Find".into(),
            find_replace_placeholder: "Replace".into(),
            find_replace_one: "Replace".into(),
            find_replace_all: "Replace All".into(),
            find_no_results: "No results".into(),
            find_match_count: "{current} of {total}".into(),
            context_menu_image_zoom: "Zoom {percent}%".into(),
            find_match_case: "Match Case".into(),
            preferences_shortcut_toggle_workspace: "Toggle Workspace".into(),
            preferences_shortcut_set_paragraph: "Paragraph".into(),
            preferences_shortcut_set_heading: "Heading {level}".into(),
            preferences_shortcut_new_tab: "New Tab".into(),
            preferences_shortcut_close_tab: "Close Tab".into(),
            preferences_shortcut_next_tab: "Next Tab".into(),
            preferences_shortcut_prev_tab: "Previous Tab".into(),
            workspace_tab_files: "Files".into(),
            workspace_tab_outline: "Outline".into(),
            menu_follow_system_appearance: "Follow System Appearance".into(),
            workspace_no_file_title: "No Markdown File Open".into(),
            workspace_no_file_message:
                "Open or save a .md file to use its folder as the workspace.".into(),
            workspace_empty_files: "No Markdown files to show".into(),
            workspace_loading_files: "Reading folder …".into(),
            workspace_tree_truncated: "Very large folder: not every file is shown. Open a smaller folder to see all of them.".into(),
            open_not_text_message: "“{file}” is not a text or Markdown file and cannot be opened. Word, OpenDocument, RTF and EPUB files open through Pandoc (File → Import…).".into(),
            workspace_empty_outline: "This document has no headings".into(),
            workspace_scan_failed_title: "Unable to Read Workspace".into(),
            open_link_title: "Open link?".into(),
            open_link_open: "Open".into(),
            open_link_cancel: "Cancel".into(),
            view_mode_source: "Source".into(),
            view_mode_switch_to_source: "Switch to Source".into(),
            view_mode_rendered: "Rendered".into(),
            view_mode_switch_to_rendered: "Switch to Rendered".into(),
            context_menu_insert: "Insert".into(),
            context_menu_table: "Table".into(),
            table_axis_align_column_left: "Align Column Left".into(),
            table_axis_align_columns_left: "Align Columns Left".into(),
            table_axis_align_column_center: "Align Column Center".into(),
            table_axis_align_columns_center: "Align Columns Center".into(),
            table_axis_align_column_right: "Align Column Right".into(),
            table_axis_align_columns_right: "Align Columns Right".into(),
            table_axis_move_column_left: "Move Column Left".into(),
            table_axis_move_columns_left: "Move Columns Left".into(),
            table_axis_move_column_right: "Move Column Right".into(),
            table_axis_move_columns_right: "Move Columns Right".into(),
            table_axis_delete_column: "Delete Column".into(),
            table_axis_delete_columns: "Delete Columns".into(),
            table_axis_move_row_up: "Move Row Up".into(),
            table_axis_move_rows_up: "Move Rows Up".into(),
            table_axis_move_row_down: "Move Row Down".into(),
            table_axis_move_rows_down: "Move Rows Down".into(),
            table_axis_delete_row: "Delete Row".into(),
            table_axis_delete_rows: "Delete Rows".into(),
            table_axis_insert_row_above: "Insert Row Above".into(),
            table_axis_insert_row_below: "Insert Row Below".into(),
            table_axis_insert_column_left: "Insert Column Left".into(),
            table_axis_insert_column_right: "Insert Column Right".into(),
            table_header_row: "Header Row".into(),
            table_insert_title: "Insert Table".into(),
            table_insert_description:
                "Create one header row and configure body rows and columns.".into(),
            table_insert_body_rows: "Body Rows".into(),
            table_insert_columns: "Columns".into(),
            table_insert_cancel: "Cancel".into(),
            table_insert_confirm: "Insert".into(),
            image_placeholder: "Image".into(),
            image_loading_without_alt: "Loading image...".into(),
            image_loading_with_alt_template: "Loading {alt}".into(),
            code_language_placeholder: "language".into(),
            table_of_contents_empty: "Table of contents: no headings yet".into(),
            status_bar_files: "Sidebar".into(),
            status_bar_mode_source: "Source".into(),
            status_bar_mode_rendered: "Rendered".into(),
            status_bar_word_count_suffix: "words".into(),
            preferences_nav_status_bar: "Status Bar".into(),
            preferences_status_bar_enabled: "Show Status Bar".into(),
            preferences_status_bar_show_word_count: "Word Count".into(),
            preferences_status_bar_show_cursor_position: "Cursor Position".into(),
            preferences_status_bar_show_sidebar_toggle: "Sidebar Toggle".into(),
            preferences_status_bar_show_mode_switch: "Mode Switch".into(),
        }
    }

    pub fn de_de() -> Self {
        Self {
            dirty_title_marker: "\u{00B7}".into(),
            unsaved_changes_title: "Ohne Speichern schließen?".into(),
            unsaved_changes_message:
                "Dieses Dokument enthält ungespeicherte Änderungen. Speichere vor dem Schließen, damit deine letzten Änderungen nicht verloren gehen."
                    .into(),
            unsaved_changes_save_and_close: "Speichern und schließen".into(),
            unsaved_changes_discard_and_close: "Verwerfen und schließen".into(),
            unsaved_changes_cancel: "Weiter bearbeiten".into(),
            drop_replace_title: "Aktuelles Dokument ersetzen?".into(),
            drop_replace_message:
                "Dieses Dokument enthält ungespeicherte Änderungen. Speichere, bevor du es durch die abgelegte Datei ersetzt, damit nichts verloren geht."
                    .into(),
            drop_replace_save_and_replace: "Speichern und ersetzen".into(),
            drop_replace_discard_and_replace: "Ohne Speichern ersetzen".into(),
            drop_replace_cancel: "Abbrechen".into(),
            drop_no_markdown_file_message:
                "Lege eine Markdown-Datei (.md oder .markdown) ab, um sie in diesem Fenster zu öffnen."
                    .into(),
            info_dialog_ok: "OK".into(),
            help_check_updates_title: "Nach Updates suchen".into(),
            help_check_updates_message: "Neueste Velin-Version wird geprüft …".into(),
            update_available_title: "Update verfügbar".into(),
            update_available_message_template:
                "Aktuelle Version: {current}\nNeueste Version: {latest}\nGitHub Releases zum Herunterladen öffnen?"
                    .into(),
            update_up_to_date_title: "Velin ist aktuell".into(),
            update_up_to_date_message_template:
                "Aktuelle Version: {current}\nVersion online: {latest}".into(),
            update_failed_title: "Update-Prüfung fehlgeschlagen".into(),
            update_failed_message_template:
                "Die Online-Prüfung auf Updates konnte nicht abgeschlossen werden: {error}".into(),
            update_open_release: "Releases öffnen".into(),
            update_later: "Später".into(),
            help_about_title: "Über Velin".into(),
            help_about_message: "Weiterentwicklung von Malte Zilinski".into(),
            help_about_github_label: "GitHub".into(),
            help_about_star_message:
                "Wenn dir dieses Projekt hilft, gib ihm gern einen Stern ⭐. Danke!".into(),
            menu_file: "Datei".into(),
            menu_export: "Exportieren".into(),
            menu_language: "Sprache".into(),
            menu_theme: "Theme".into(),
            menu_workspace: "Arbeitsbereich".into(),
            menu_help: "Hilfe".into(),
            menu_add_language_config: "Sprachdatei hinzufügen".into(),
            menu_add_theme_config: "Theme-Datei hinzufügen".into(),
            menu_new_window: "Neues Fenster".into(),
            menu_close_window: "Fenster schließen".into(),
            menu_new_tab: "Neuer Tab".into(),
            menu_close_tab: "Tab schließen".into(),
            tab_untitled: "Unbenannt".into(),
            menu_open_file: "Datei öffnen".into(),
            menu_open_recent_file: "Zuletzt geöffnet".into(),
            menu_preferences: "Einstellungen".into(),
            menu_no_recent_files: "Keine zuletzt geöffneten Dateien".into(),
            menu_save: "Speichern".into(),
            menu_save_as: "Speichern unter".into(),
            menu_quit: "Beenden".into(),
            menu_export_html: "HTML".into(),
            menu_export_pdf: "PDF".into(),
            menu_check_updates: "Nach Updates suchen".into(),
            menu_about: "Über".into(),
            menu_install_cli_tool: "Kommandozeilenbefehl installieren".into(),
            menu_uninstall_cli_tool: "Kommandozeilenbefehl entfernen".into(),
            menu_toggle_workspace: "Arbeitsbereich ein-/ausblenden".into(),
            menu_view: "Ansicht".into(),
            menu_auto_pair: "Klammern und Anführungszeichen automatisch schließen".into(),
            menu_focus_mode: "Fokus-Modus".into(),
            menu_typewriter_mode: "Schreibmaschinen-Modus".into(),
            menu_read_only: "Schreibschutz".into(),
            status_read_only: "Schreibgeschützt".into(),
            menu_spellcheck: "Rechtschreibprüfung".into(),
            menu_spellcheck_language: "Sprache der Rechtschreibprüfung".into(),
            context_spelling_add: "Zum Wörterbuch hinzufügen".into(),
            context_spelling_ignore: "Ignorieren".into(),
            context_spelling_no_suggestions: "Keine Vorschläge".into(),
            spelling_download_failed_title: "Wörterbuch konnte nicht geladen werden".into(),
            quick_open_placeholder: "Gehe zu Datei …".into(),
            help_about_origin: "Basiert auf Velotype von manyougz und Mitwirkenden, Apache-Lizenz 2.0".into(),
            menu_quick_start: "Schnellstart".into(),
            menu_markdown_reference: "Markdown-Referenz".into(),
            menu_keyboard_shortcuts: "Tastenkürzel".into(),
            menu_open_theme_folder: "Theme-Ordner öffnen".into(),
            menu_toolbar: "Werkzeugleiste".into(),
            workspace_tab_articles: "Artikel".into(),
            workspace_articles_loading: "Dokumente werden gelesen …".into(),
            workspace_tab_links: "Links".into(),
            workspace_links_loading: "Links werden gelesen …".into(),
            workspace_backlinks_heading: "Verlinkt von".into(),
            workspace_backlinks_empty: "Kein anderes Dokument verweist hierher.".into(),
            link_rewrite_title: "Links anpassen?".into(),
            link_rewrite_message: "{links} Links in {files} Dokumenten verweisen auf „{name}“. Sollen sie an den neuen Ort angepasst werden?".into(),
            link_rewrite_cloud_skipped: "{count} Dokumente liegen nur in der Cloud und ließen sich nicht laden; Links darin wurden nicht geprüft.".into(),
            link_rewrite_button: "Anpassen".into(),
            workspace_tags_document: "Tags dieses Dokuments".into(),
            workspace_tags_all: "Alle Tags".into(),
            workspace_outgoing_heading: "Verweist auf".into(),
            workspace_outgoing_missing: "fehlt".into(),
            workspace_mentions_heading: "Unverlinkte Erwähnungen".into(),
            workspace_menu_open_in_new_window: "In neuem Fenster öffnen".into(),
            context_menu_search_web: "Mit Google nach „{text}“ suchen".into(),
            menu_copy_image: "Bild kopieren".into(),
            menu_set_image_root: "Bildstammordner festlegen…".into(),
            menu_insert_image: "Bild einfügen…".into(),
            menu_reveal_image_file: "Speicherort des Bildes öffnen".into(),
            menu_zoom_image: "Bildgröße".into(),
            menu_toggle_image_syntax: "Zwischen Markdown- und HTML-Syntax wechseln".into(),
            menu_copy_image_to: "Bild kopieren nach…".into(),
            menu_move_image_to: "Bild verschieben nach…".into(),
            menu_delete_image_file: "Bilddatei löschen".into(),
            image_menu_no_image: "Setze den Cursor zuerst in ein Bild.".into(),
            image_menu_no_local_image: "Das geht nur bei einem Bild, das als Datei auf diesem Rechner liegt.".into(),
            image_delete_confirm: "„{file}“ in den Papierkorb verschieben und das Bild aus dem Dokument entfernen?".into(),
            image_delete_button: "In den Papierkorb".into(),
            menu_move_document: "Verschieben nach…".into(),
            menu_properties: "Eigenschaften".into(),
            move_failed_title: "Datei konnte nicht verschoben werden".into(),
            properties_path: "Pfad".into(),
            properties_size: "Größe".into(),
            properties_created: "Erstellt".into(),
            properties_modified: "Geändert".into(),
            properties_words: "Wörter".into(),
            properties_characters: "Zeichen".into(),
            properties_lines: "Zeilen".into(),
            properties_encoding: "Kodierung".into(),
            properties_not_saved: "Noch nicht gespeichert".into(),
            menu_export_again: "Mit vorherigen Einstellungen exportieren".into(),
            menu_export_html_plain: "HTML (ohne Styles)".into(),
            export_again_nothing: "Dieses Dokument wurde noch nicht exportiert. Exportiere es einmal über das Export-Menü, danach wiederholt Strg+Shift+E diesen Export.".into(),
            menu_autosave: "Automatisch speichern".into(),
            menu_show_backups: "Sicherungskopien anzeigen".into(),
            backups_none: "Von dieser Datei gibt es noch keine Sicherungskopie. Velin kopiert eine Datei, bevor das Speichern sie überschreibt (höchstens alle 10 Minuten, die letzten 20 Kopien bleiben erhalten).".into(),
            menu_source_mode: "Quelltextmodus".into(),
            menu_image: "Bild".into(),
            menu_upload_image: "Bild hochladen".into(),
            menu_upload_all_images: "Alle lokalen Bilder hochladen".into(),
            image_upload_failed_title: "Bild-Upload fehlgeschlagen".into(),
            image_upload_no_command: "Es ist kein Upload-Befehl eingestellt. Trage ihn unter Einstellungen → Bild ein, zum Beispiel \"picgo upload\".".into(),
            image_upload_nothing: "Es gibt kein lokales Bild zum Hochladen.".into(),
            preferences_image_paste_upload: "Mit dem Upload-Befehl hochladen".into(),
            preferences_image_upload_command: "Upload-Befehl".into(),
            preferences_image_upload_help: "Wird mit den Bilddateien als Argumenten aufgerufen und muss in den letzten Zeilen je Bild eine URL ausgeben, etwa PicGo (\"picgo upload\") oder ein eigenes Skript.".into(),
            menu_print: "Drucken…".into(),
            menu_import: "Importieren…".into(),
            pandoc_missing_title: "Pandoc ist nicht installiert".into(),
            pandoc_missing_message: "Für den Export nach Word, OpenDocument, LaTeX und andere Formate sowie für den Import wird Pandoc benötigt. Installiere es von pandoc.org und versuche es dann erneut.".into(),
            pandoc_open_download_page: "Download-Seite öffnen".into(),
            menu_emoji_picker: "Emoji und Symbole…".into(),
            emoji_search_placeholder: "Emoji suchen (englischer Name oder :Kürzel:)".into(),
            emoji_no_results: "Kein Emoji gefunden".into(),
            menu_smart_punctuation: "Typografische Zeichen".into(),
            menu_smart_quotes: "Typografische Anführungszeichen".into(),
            menu_smart_dashes: "Typografische Striche".into(),
            menu_line_endings: "Zeilenenden".into(),
            menu_line_ending_crlf: "Windows (CRLF)".into(),
            menu_line_ending_lf: "Unix (LF)".into(),
            menu_final_newline: "Beim Speichern mit Zeilenumbruch enden".into(),
            menu_status_bar: "Statusleiste".into(),
            menu_toggle_full_screen: "Vollbild umschalten".into(),
            menu_always_on_top: "Immer im Vordergrund".into(),
            menu_actual_size: "Originalgröße".into(),
            menu_zoom_in: "Vergrößern".into(),
            menu_zoom_out: "Verkleinern".into(),
            menu_selection: "Auswahl".into(),
            menu_select_line: "Zeile/Satz auswählen".into(),
            menu_select_styled_scope: "Formatbereich auswählen".into(),
            menu_select_word: "Wort auswählen".into(),
            menu_select_block: "Absatz/Block auswählen".into(),
            menu_jump_to_selection: "Zur Auswahl springen".into(),
            menu_delete: "Löschen".into(),
            menu_delete_word: "Wort löschen".into(),
            menu_delete_line: "Zeile/Satz löschen".into(),
            menu_delete_styled_scope: "Formatbereich löschen".into(),
            menu_delete_block: "Absatz/Block löschen".into(),
            workspace_menu_open: "Öffnen".into(),
            workspace_menu_new_file: "Neue Datei".into(),
            workspace_menu_new_folder: "Neuer Ordner".into(),
            workspace_menu_rename: "Umbenennen …".into(),
            workspace_menu_delete: "In den Papierkorb".into(),
            workspace_menu_copy_path: "Pfad kopieren".into(),
            menu_reveal_in_file_manager: "Im Dateimanager zeigen".into(),
            menu_reveal_in_sidebar: "In Seitenleiste zeigen".into(),
            menu_reload_from_disk: "Von Festplatte neu laden".into(),
            menu_save_all: "Alle speichern".into(),
            menu_reopen_closed_tab: "Geschlossenen Tab wieder öffnen".into(),
            menu_clear_recent: "Liste leeren".into(),
            menu_delete_file: "Datei in den Papierkorb …".into(),
            workspace_name_invalid: "Dieser Name ist ungültig.".into(),
            workspace_name_exists: "Es gibt bereits eine Datei oder einen Ordner mit diesem Namen.".into(),
            workspace_default_file_name: "Unbenannt".into(),
            workspace_default_folder_name: "Neuer Ordner".into(),
            workspace_delete_confirm_message: "„{name}“ in den Papierkorb verschieben?".into(),
            workspace_delete_dirty_message: "„{name}“ ist mit ungespeicherten Änderungen geöffnet. Bitte zuerst speichern oder schließen.".into(),
            file_operation_failed_title: "Dateiaktion fehlgeschlagen".into(),
            reload_confirm_message: "Ungespeicherte Änderungen verwerfen und „{name}“ neu von der Festplatte laden?".into(),
            reload_confirm_button: "Neu laden".into(),
            menu_edit: "Bearbeiten".into(),
            menu_copy_as_plain_text: "Als reinen Text kopieren".into(),
            menu_copy_as_html: "Als HTML kopieren".into(),
            menu_paste_as_plain_text: "Als Text einfügen".into(),
            menu_paragraph: "Absatz".into(),
            menu_format: "Format".into(),
            menu_heading_increase: "Überschriftenebene erhöhen".into(),
            menu_heading_decrease: "Überschriftenebene verringern".into(),
            menu_insert_table: "Tabelle …".into(),
            menu_code_block: "Codeblock".into(),
            menu_math_block: "Matheblock".into(),
            menu_quote: "Zitat".into(),
            menu_ordered_list: "Nummerierte Liste".into(),
            menu_bullet_list: "Aufzählung".into(),
            menu_task_list: "Aufgabenliste".into(),
            menu_task_status: "Aufgabenstatus umschalten".into(),
            menu_callout: "Hinweisblock".into(),
            menu_callout_note: "Hinweis".into(),
            menu_callout_tip: "Tipp".into(),
            menu_callout_important: "Wichtig".into(),
            menu_callout_warning: "Warnung".into(),
            menu_callout_caution: "Vorsicht".into(),
            menu_link_reference: "Linkreferenz".into(),
            menu_footnote: "Fußnote".into(),
            menu_horizontal_rule: "Trennlinie".into(),
            menu_table_of_contents: "Inhaltsverzeichnis".into(),
            menu_front_matter: "YAML-Front-Matter".into(),
            menu_strikethrough: "Durchgestrichen".into(),
            menu_highlight: "Markierung".into(),
            menu_superscript: "Hochgestellt".into(),
            menu_subscript: "Tiefgestellt".into(),
            menu_inline_math: "Inline-Mathe".into(),
            menu_comment: "Kommentar".into(),
            menu_link: "Link".into(),
            menu_clear_format: "Formatierung entfernen".into(),
            menu_open_folder: "Ordner öffnen …".into(),
            menu_daily_note: "Heutige Notiz".into(),
            graph_empty: "Keine Notizen".into(),
            graph_all: "Alle Notizen".into(),
            graph_local: "Lokal".into(),
            graph_title: "Graph".into(),
            graph_filter_placeholder: "Filtern (tag:#x, path:y)".into(),
            graph_orphans: "Ohne Links".into(),
            graph_colors_none: "Farben: keine".into(),
            graph_colors_folder: "Farben: Ordner".into(),
            graph_colors_tag: "Farben: Tag".into(),
            query_truncated: "{count} weitere nicht angezeigt".into(),
            query_file_column: "Datei".into(),
            query_no_results: "Keine passenden Notizen".into(),
            query_error: "Fehler in der Abfrage".into(),
            query_loading: "Notizen werden gelesen …".into(),
            template_empty: "Keine Vorlagen in {folder}".into(),
            template_placeholder: "Vorlage suchen".into(),
            menu_insert_template: "Vorlage einfügen …".into(),
            menu_close_folder: "Ordner schließen".into(),
            open_folder_prompt: "Ordner öffnen".into(),
            workspace_search_placeholder: "Im Ordner suchen …".into(),
            workspace_search_no_results: "Keine Treffer in diesem Ordner".into(),
            workspace_replace_placeholder: "In Dateien ersetzen".into(),
            workspace_search_whole_word: "Nur ganzes Wort (Alt+W)".into(),
            workspace_search_regex: "Regulären Ausdruck verwenden (Alt+R)".into(),
            workspace_search_match_case: "Groß-/Kleinschreibung beachten (Alt+C)".into(),
            workspace_search_toggle_replace: "Ersetzen ein-/ausblenden".into(),
            workspace_search_summary: "{matches} Treffer in {files} Dateien".into(),
            workspace_search_truncated: "nur die ersten {shown} Zeilen werden angezeigt".into(),
            workspace_search_invalid_regex: "Ungültiger regulärer Ausdruck".into(),
            workspace_replace_title: "In Dateien ersetzen".into(),
            workspace_replace_confirm_message: "{matches} Treffer in {files} Dateien durch „{replacement}“ ersetzen? Die Dateien werden sofort gespeichert; das lässt sich nicht rückgängig machen.".into(),
            workspace_replace_confirm_button: "Alle ersetzen".into(),
            workspace_replace_done_message: "{matches} Treffer in {files} Dateien ersetzt.".into(),
            workspace_replace_skipped: "Übersprungen, weil ungespeicherte Änderungen offen sind:".into(),
            workspace_replace_failed: "Konnten nicht geschrieben werden:".into(),
            link_rewrite_changed_meanwhile: "Seit der Prüfung geändert, nicht angefasst:".into(),
            preferences_shortcut_quick_open: "Schnell öffnen".into(),
            preferences_shortcut_search_workspace: "Im Ordner suchen".into(),
            open_markdown_files_prompt: "Markdown-Dateien öffnen".into(),
            add_language_config_prompt: "Sprachdatei auswählen".into(),
            add_theme_config_prompt: "Theme-Datei auswählen".into(),
            open_failed_title: "Öffnen fehlgeschlagen".into(),
            export_succeeded_title: "Export abgeschlossen".into(),
            export_succeeded_message_template: "Das Dokument wurde gespeichert unter:\n{path}".into(),
            export_open_file: "Öffnen".into(),
            export_close: "Schließen".into(),
            export_pdf_browser_missing_title: "PDF-Export benötigt einen Browser".into(),
            export_pdf_browser_missing_message: "Velin erstellt PDFs mit Google Chrome, Microsoft Edge oder Chromium, aber keiner dieser Browser wurde gefunden.\n\nInstallieren Sie einen dieser Browser oder setzen Sie die Umgebungsvariable CHROME auf den Pfad der Browser-Programmdatei und versuchen Sie es erneut. Sie können das Dokument stattdessen als HTML exportieren.".into(),
            export_as_html_instead: "Als HTML exportieren".into(),
            export_cancel: "Abbrechen".into(),
            preferences_nav_export: "Export".into(),
            preferences_pdf_paper_size: "PDF-Papierformat".into(),
            preferences_pdf_orientation: "Ausrichtung".into(),
            preferences_pdf_orientation_portrait: "Hochformat".into(),
            preferences_pdf_orientation_landscape: "Querformat".into(),
            preferences_pdf_margin: "Seitenrand".into(),
            preferences_pdf_page_numbers: "Seitenzahlen in der Fußzeile".into(),
            recent_file_missing_title: "Datei nicht gefunden".into(),
            recent_file_missing_message_template:
                "Diese zuletzt geöffnete Datei existiert nicht mehr und wurde aus der Liste entfernt:\n{path}"
                    .into(),
            save_failed_title: "Speichern fehlgeschlagen".into(),
            export_failed_title: "Export fehlgeschlagen".into(),
            image_paste_failed_title: "Bild konnte nicht eingefügt werden".into(),
            config_import_failed_title: "Import fehlgeschlagen".into(),
            preferences_window_title: "Einstellungen".into(),
            preferences_nav_file: "Datei".into(),
            preferences_nav_theme: "Theme".into(),
            preferences_nav_image: "Bilder".into(),
            preferences_nav_shortcuts: "Tastenkürzel".into(),
            preferences_startup_option: "Beim Start".into(),
            preferences_startup_new_file: "Neue Markdown-Datei".into(),
            preferences_startup_last_opened_file: "Zuletzt geöffnete Markdown-Datei".into(),
            preferences_local_theme: "Lokales Theme".into(),
            preferences_font_body: "Schrift für Text".into(),
            preferences_font_code: "Schrift für Code".into(),
            preferences_font_ui: "Schrift der Oberfläche".into(),
            preferences_font_help: "Installierte Schriftfamilien, durch Kommas getrennt. Anführungszeichen sind erlaubt; Änderungen gelten nach dem Speichern.".into(),
            preferences_font_unavailable_template: "Keine der gewählten Schriften ist verfügbar. Die Standardschrift des Systems wird verwendet.".into(),
            preferences_font_error_empty: "Gib mindestens eine Schriftfamilie an.".into(),
            preferences_font_error_unterminated_quote: "Bei einer Schriftfamilie fehlt das schließende Anführungszeichen.".into(),
            preferences_image_insert_behavior: "Beim Einfügen von Bildern …".into(),
            preferences_image_paste_none: "Nichts weiter tun".into(),
            preferences_image_paste_copy_to_document_folder:
                "Bild in den Ordner ./ kopieren".into(),
            preferences_image_paste_copy_to_assets_folder:
                "Bild in den Ordner ./assets kopieren".into(),
            preferences_image_paste_copy_to_named_assets_folder:
                "Bild in den Ordner ./${filename}.assets kopieren".into(),
            preferences_save: "Speichern".into(),
            preferences_cancel: "Abbrechen".into(),
            preferences_save_failed_title: "Einstellungen konnten nicht gespeichert werden".into(),
            preferences_shortcuts_group_file: "Datei".into(),
            preferences_shortcuts_group_edit: "Bearbeiten".into(),
            preferences_shortcuts_group_navigation: "Bewegen und Auswählen".into(),
            preferences_shortcuts_group_formatting: "Formatierung".into(),
            preferences_shortcuts_group_block: "Blöcke".into(),
            preferences_shortcuts_group_other: "Sonstiges".into(),
            preferences_shortcut_record: "Aufnehmen".into(),
            preferences_shortcut_reset: "Zurücksetzen".into(),
            preferences_shortcut_recording: "Tastenkürzel drücken …".into(),
            preferences_shortcut_conflict_template:
                "Dieses Tastenkürzel ist bereits für {command} vergeben".into(),
            preferences_shortcut_invalid_template:
                "Das Tastenkürzel {shortcut} kann nicht verwendet werden".into(),
            preferences_shortcut_newline: "Neue Zeile".into(),
            preferences_shortcut_delete_back: "Rückwärts löschen".into(),
            preferences_shortcut_delete: "Vorwärts löschen".into(),
            preferences_shortcut_word_delete_back: "Wort rückwärts löschen".into(),
            preferences_shortcut_word_delete_forward: "Wort vorwärts löschen".into(),
            preferences_shortcut_focus_prev: "Nach oben".into(),
            preferences_shortcut_focus_next: "Nach unten".into(),
            preferences_shortcut_move_left: "Nach links".into(),
            preferences_shortcut_move_right: "Nach rechts".into(),
            preferences_shortcut_word_move_left: "Wort nach links".into(),
            preferences_shortcut_word_move_right: "Wort nach rechts".into(),
            preferences_shortcut_home: "Zeilenanfang".into(),
            preferences_shortcut_end: "Zeilenende".into(),
            preferences_shortcut_block_up: "Block nach oben".into(),
            preferences_shortcut_block_down: "Block nach unten".into(),
            preferences_shortcut_page_up: "Seite nach oben".into(),
            preferences_shortcut_page_down: "Seite nach unten".into(),
            preferences_shortcut_jump_to_top: "Zum Anfang springen".into(),
            preferences_shortcut_jump_to_bottom: "Zum Ende springen".into(),
            preferences_shortcut_select_left: "Nach links auswählen".into(),
            preferences_shortcut_select_right: "Nach rechts auswählen".into(),
            preferences_shortcut_word_select_left: "Wort nach links auswählen".into(),
            preferences_shortcut_word_select_right: "Wort nach rechts auswählen".into(),
            preferences_shortcut_select_home: "Bis Zeilenanfang auswählen".into(),
            preferences_shortcut_select_end: "Bis Zeilenende auswählen".into(),
            preferences_shortcut_select_all: "Alles auswählen".into(),
            preferences_shortcut_copy: "Kopieren".into(),
            preferences_shortcut_cut: "Ausschneiden".into(),
            preferences_shortcut_paste: "Einfügen".into(),
            preferences_shortcut_undo: "Rückgängig".into(),
            preferences_shortcut_redo: "Wiederholen".into(),
            preferences_shortcut_bold_selection: "Fett".into(),
            preferences_shortcut_italic_selection: "Kursiv".into(),
            preferences_shortcut_underline_selection: "Unterstrichen".into(),
            preferences_shortcut_code_selection: "Inline-Code".into(),
            preferences_shortcut_indent_block: "Block einrücken".into(),
            preferences_shortcut_outdent_block: "Block ausrücken".into(),
            preferences_shortcut_exit_code_block: "Codeblock verlassen".into(),
            preferences_shortcut_save_document: "Dokument speichern".into(),
            preferences_shortcut_save_document_as: "Dokument speichern unter".into(),
            preferences_shortcut_new_window: "Neues Fenster".into(),
            preferences_shortcut_open_file: "Datei öffnen".into(),
            preferences_shortcut_quit_application: "Programm beenden".into(),
            preferences_shortcut_close_window: "Fenster schließen".into(),
            preferences_shortcut_dismiss_transient_ui: "Einblendungen schließen".into(),
            preferences_shortcut_toggle_view_mode: "Ansicht wechseln".into(),
            preferences_shortcut_find: "Suchen".into(),
            preferences_shortcut_find_replace: "Suchen und ersetzen".into(),
            preferences_shortcut_find_next: "Weitersuchen".into(),
            preferences_shortcut_find_previous: "Rückwärts suchen".into(),
            find_placeholder: "Suchen".into(),
            find_replace_placeholder: "Ersetzen durch".into(),
            find_replace_one: "Ersetzen".into(),
            find_replace_all: "Alle ersetzen".into(),
            find_no_results: "Keine Treffer".into(),
            find_match_count: "{current} von {total}".into(),
            context_menu_image_zoom: "Zoom {percent} %".into(),
            find_match_case: "Groß-/Kleinschreibung beachten".into(),
            preferences_shortcut_toggle_workspace: "Arbeitsbereich ein-/ausblenden".into(),
            preferences_shortcut_set_paragraph: "Absatz".into(),
            preferences_shortcut_set_heading: "Überschrift {level}".into(),
            preferences_shortcut_new_tab: "Neuer Tab".into(),
            preferences_shortcut_close_tab: "Tab schließen".into(),
            preferences_shortcut_next_tab: "Nächster Tab".into(),
            preferences_shortcut_prev_tab: "Vorheriger Tab".into(),
            workspace_tab_files: "Dateien".into(),
            workspace_tab_outline: "Gliederung".into(),
            menu_follow_system_appearance: "Systemdarstellung folgen".into(),
            workspace_no_file_title: "Keine Markdown-Datei geöffnet".into(),
            workspace_no_file_message:
                "Öffne oder speichere eine .md-Datei, um ihren Ordner als Arbeitsbereich zu nutzen."
                    .into(),
            workspace_empty_files: "Keine Markdown-Dateien vorhanden".into(),
            workspace_loading_files: "Ordner wird gelesen …".into(),
            workspace_tree_truncated: "Sehr großer Ordner: Nicht alle Dateien werden angezeigt. Öffne einen kleineren Ordner, um alle zu sehen.".into(),
            open_not_text_message: "„{file}“ ist keine Text- oder Markdown-Datei und kann nicht geöffnet werden. Word-, OpenDocument-, RTF- und EPUB-Dateien öffnen sich über Pandoc (Datei → Importieren…).".into(),
            workspace_empty_outline: "Dieses Dokument hat keine Überschriften".into(),
            workspace_scan_failed_title: "Arbeitsbereich konnte nicht gelesen werden".into(),
            open_link_title: "Link öffnen?".into(),
            open_link_open: "Öffnen".into(),
            open_link_cancel: "Abbrechen".into(),
            view_mode_source: "Quelltext".into(),
            view_mode_switch_to_source: "Zum Quelltext wechseln".into(),
            view_mode_rendered: "Vorschau".into(),
            view_mode_switch_to_rendered: "Zur Vorschau wechseln".into(),
            context_menu_insert: "Einfügen".into(),
            context_menu_table: "Tabelle".into(),
            table_axis_align_column_left: "Spalte links ausrichten".into(),
            table_axis_align_columns_left: "Spalten links ausrichten".into(),
            table_axis_align_column_center: "Spalte zentrieren".into(),
            table_axis_align_columns_center: "Spalten zentrieren".into(),
            table_axis_align_column_right: "Spalte rechts ausrichten".into(),
            table_axis_align_columns_right: "Spalten rechts ausrichten".into(),
            table_axis_move_column_left: "Spalte nach links".into(),
            table_axis_move_columns_left: "Spalten nach links".into(),
            table_axis_move_column_right: "Spalte nach rechts".into(),
            table_axis_move_columns_right: "Spalten nach rechts".into(),
            table_axis_delete_column: "Spalte löschen".into(),
            table_axis_delete_columns: "Spalten löschen".into(),
            table_axis_move_row_up: "Zeile nach oben".into(),
            table_axis_move_rows_up: "Zeilen nach oben".into(),
            table_axis_move_row_down: "Zeile nach unten".into(),
            table_axis_move_rows_down: "Zeilen nach unten".into(),
            table_axis_delete_row: "Zeile löschen".into(),
            table_axis_delete_rows: "Zeilen löschen".into(),
            table_axis_insert_row_above: "Zeile oberhalb einfügen".into(),
            table_axis_insert_row_below: "Zeile unterhalb einfügen".into(),
            table_axis_insert_column_left: "Spalte links einfügen".into(),
            table_axis_insert_column_right: "Spalte rechts einfügen".into(),
            table_header_row: "Kopfzeile".into(),
            table_insert_title: "Tabelle einfügen".into(),
            table_insert_description:
                "Erstellt eine Kopfzeile; Anzahl der Zeilen und Spalten festlegen.".into(),
            table_insert_body_rows: "Zeilen".into(),
            table_insert_columns: "Spalten".into(),
            table_insert_cancel: "Abbrechen".into(),
            table_insert_confirm: "Einfügen".into(),
            image_placeholder: "Bild".into(),
            image_loading_without_alt: "Bild wird geladen …".into(),
            image_loading_with_alt_template: "{alt} wird geladen".into(),
            code_language_placeholder: "Sprache".into(),
            table_of_contents_empty: "Inhaltsverzeichnis: noch keine Überschriften".into(),
            status_bar_files: "Seitenleiste".into(),
            status_bar_mode_source: "Quelltext".into(),
            status_bar_mode_rendered: "Vorschau".into(),
            status_bar_word_count_suffix: "Wörter".into(),
            preferences_nav_status_bar: "Statusleiste".into(),
            preferences_status_bar_enabled: "Statusleiste anzeigen".into(),
            preferences_status_bar_show_word_count: "Wortzahl".into(),
            preferences_status_bar_show_cursor_position: "Cursorposition".into(),
            preferences_status_bar_show_sidebar_toggle: "Seitenleisten-Schalter".into(),
            preferences_status_bar_show_mode_switch: "Ansichtsumschalter".into(),
            update_downloading: "Velin {version} wird heruntergeladen und geprüft …".into(),
            update_ready_message: "Velin {version} wurde heruntergeladen und geprüft. Jetzt installieren und neu starten?".into(),
            update_restart: "Aktualisieren und neu starten".into(),
            update_status_ready: "Auf {version} aktualisieren und neu starten".into(),
            update_save_first_message: "Speichere die Änderungen dieses Fensters und klicke dann erneut auf „Aktualisieren und neu starten“. Das Fenster bleibt beim Speichern offen.".into(),
            preferences_nav_settings: "Einstellungen".into(),
            preferences_updates_auto_download: "Updates automatisch herunterladen".into(),
            preferences_updates_auto_download_hint: "Beim Start automatisch nach der neuesten stabilen Version suchen und sie herunterladen.".into(),
            preferences_file_associations: "Markdown-Dateizuordnung (.md)".into(),
            preferences_associate_formats: "Formate zuordnen".into(),
            preferences_file_associations_checking: "Dateizuordnungen werden geprüft …".into(),
            preferences_file_associations_associated: "Mit Velin verknüpft.".into(),
            preferences_file_associations_pending: "Bestätige Velin in den Standard-App-Einstellungen deines Systems.".into(),
            preferences_file_associations_failed: "Dateizuordnungen konnten nicht geprüft oder geändert werden: {error}".into(),
            image_paste_picgo_failed_title: "PicGo-Upload fehlgeschlagen".into(),
            image_paste_picgo_fallback_message: "Die Bilder wurden mit der bisherigen lokalen Ablage eingefügt.".into(),
            image_paste_picgo_waiting: "Warte auf Bild-Links …".into(),
            preferences_image_paste_picgo: "PicGo verwenden".into(),
            preferences_picgo_server_url: "PicGo-Server-Adresse".into(),
            preferences_picgo_checking: "PicGo-Server wird geprüft …".into(),
            preferences_picgo_available: "PicGo-Server ist erreichbar".into(),
            preferences_picgo_legacy: "Lokaler Server erreichbar; der Upload wird beim Einfügen geprüft".into(),
            preferences_picgo_unavailable: "PicGo-Server nicht erreichbar; Bilder werden mit der bisherigen lokalen Ablage eingefügt".into(),
        }
    }

    /// Returns a built-in string set for a supported language id.
    pub fn for_language_id(language_id: &str) -> Option<Self> {
        match language_id {
            "zh-CN" => Some(Self::zh_cn()),
            "en-US" => Some(Self::en_us()),
            "de-DE" => Some(Self::de_de()),
            _ => None,
        }
    }
}

/// Metadata for a selectable UI language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageCatalogEntry {
    /// Identifier accepted by [`I18nManager::set_language_by_id`].
    pub id: String,
    /// Human-readable language label in selection menus.
    pub name: String,
}

/// Persisted identifier for built-in Simplified Chinese.
const BUILTIN_LANGUAGE_ZH_CN_ID: &str = "zh-CN";
/// Native-language display name of the Simplified Chinese pack.
const BUILTIN_LANGUAGE_ZH_CN_NAME: &str = "简体中文";
/// Persisted identifier for built-in English.
const BUILTIN_LANGUAGE_EN_US_ID: &str = "en-US";
/// Display name of the built-in English pack.
const BUILTIN_LANGUAGE_EN_US_NAME: &str = "English";
const BUILTIN_LANGUAGE_DE_DE_ID: &str = "de-DE";
const BUILTIN_LANGUAGE_DE_DE_NAME: &str = "Deutsch";

/// Lists built-in languages in menu order, Chinese before English.
fn builtin_language_catalog() -> Vec<LanguageCatalogEntry> {
    vec![
        LanguageCatalogEntry {
            id: BUILTIN_LANGUAGE_ZH_CN_ID.into(),
            name: BUILTIN_LANGUAGE_ZH_CN_NAME.into(),
        },
        LanguageCatalogEntry {
            id: BUILTIN_LANGUAGE_EN_US_ID.into(),
            name: BUILTIN_LANGUAGE_EN_US_NAME.into(),
        },
        LanguageCatalogEntry {
            id: BUILTIN_LANGUAGE_DE_DE_ID.into(),
            name: BUILTIN_LANGUAGE_DE_DE_NAME.into(),
        },
    ]
}

/// A JSON language pack with metadata and fallback-completed strings.
#[derive(Debug, Clone, Serialize)]
#[allow(dead_code)]
pub struct I18nLanguagePack {
    /// Language identifier used for selection and fallback lookup.
    pub id: String,
    /// Display name, defaulting to the built-in name or identifier when parsed directly.
    pub name: String,
    /// Optional pack author metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Optional pack description metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Optional pack version metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Optional pack homepage metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// Optional pack license metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// Complete strings after filling omissions from the ID's built-in set or English.
    pub strings: I18nStrings,
}

/// Partial JSON pack input used before ID-specific string fallback is applied.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct I18nLanguagePackDe {
    /// Required language identifier.
    id: String,
    /// Optional display name; direct parsing can infer one.
    name: Option<String>,
    /// Optional author carried into the resolved pack.
    author: Option<String>,
    /// Optional description carried into the resolved pack.
    description: Option<String>,
    /// Optional version carried into the resolved pack.
    version: Option<String>,
    /// Optional homepage carried into the resolved pack.
    homepage: Option<String>,
    /// Optional license carried into the resolved pack.
    license: Option<String>,
    /// Optional overrides, defaulting to an entirely absent string set.
    #[serde(default)]
    strings: I18nStringsDe,
}

#[allow(dead_code)]
impl I18nLanguagePack {
    /// Parses strict JSON, prunes empty values, and fills missing strings by language ID.
    /// Unlike importing, direct parsing permits built-in IDs and an omitted name.
    pub fn from_json(json: &str) -> anyhow::Result<Self> {
        let mut value: Value = serde_json::from_str(json)?;
        prune_empty_json_values(&mut value);
        Self::from_value(value)
    }

    /// Deserializes pack metadata and resolves partial strings without import validation.
    fn from_value(value: Value) -> anyhow::Result<Self> {
        let raw: I18nLanguagePackDe = serde_json::from_value(value)?;
        Ok(Self::from_partial(raw))
    }

    /// Completes strings from a matching built-in language or English and infers a name.
    fn from_partial(raw: I18nLanguagePackDe) -> Self {
        let fallback = I18nStrings::for_language_id(&raw.id).unwrap_or_else(I18nStrings::en_us);
        let name = raw
            .name
            .unwrap_or_else(|| language_name_for_id(&raw.id).unwrap_or(&raw.id).to_string());
        Self {
            id: raw.id,
            name,
            author: raw.author,
            description: raw.description,
            version: raw.version,
            homepage: raw.homepage,
            license: raw.license,
            strings: raw.strings.into_strings(fallback),
        }
    }
}

#[allow(dead_code)]
/// Returns the display name of an exact built-in language ID.
fn language_name_for_id(language_id: &str) -> Option<&'static str> {
    match language_id {
        BUILTIN_LANGUAGE_ZH_CN_ID => Some(BUILTIN_LANGUAGE_ZH_CN_NAME),
        BUILTIN_LANGUAGE_EN_US_ID => Some(BUILTIN_LANGUAGE_EN_US_NAME),
        BUILTIN_LANGUAGE_DE_DE_ID => Some(BUILTIN_LANGUAGE_DE_DE_NAME),
        _ => None,
    }
}

/// Identifies reserved language IDs that imported packs may not replace.
fn is_builtin_language_id(language_id: &str) -> bool {
    matches!(
        language_id,
        BUILTIN_LANGUAGE_ZH_CN_ID | BUILTIN_LANGUAGE_EN_US_ID | BUILTIN_LANGUAGE_DE_DE_ID
    )
}

/// Accepts nonblank ASCII IDs containing a letter and only alphanumerics or `-_.`.
fn is_valid_custom_language_id(language_id: &str) -> bool {
    !language_id.trim().is_empty()
        && language_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        && language_id.chars().any(|ch| ch.is_ascii_alphabetic())
}

/// Uses the first supported preferred locale, mapping `zh` to Chinese and `en` to English.
/// Falls back to English when no locale matches.
pub fn language_id_for_locale_preferences<I, S>(locales: I) -> &'static str
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    locales
        .into_iter()
        .find_map(|locale| language_id_for_locale(locale.as_ref()))
        .unwrap_or(BUILTIN_LANGUAGE_EN_US_ID)
}

/// Matches a locale's language after removing encoding/modifiers and normalizing separators.
fn language_id_for_locale(locale: &str) -> Option<&'static str> {
    let locale = locale.trim();
    if locale.is_empty() {
        return None;
    }

    let no_encoding = locale
        .split_once('.')
        .map_or(locale, |(locale, _encoding)| locale);
    let no_modifier = no_encoding
        .split_once('@')
        .map_or(no_encoding, |(locale, _modifier)| locale);
    let locale = no_modifier.replace('_', "-");
    let language = locale.split('-').next()?.to_ascii_lowercase();
    if !language.chars().all(|ch| ch.is_ascii_alphabetic()) {
        return None;
    }

    match language.as_str() {
        "zh" => Some(BUILTIN_LANGUAGE_ZH_CN_ID),
        "en" => Some(BUILTIN_LANGUAGE_EN_US_ID),
        "de" => Some(BUILTIN_LANGUAGE_DE_DE_ID),
        _ => None,
    }
}

/// Global singleton that holds the current UI language strings.
pub struct I18nManager {
    /// Identifier associated with the active strings.
    current_language_id: String,
    /// Shared snapshot used by menus and rendering.
    strings: Arc<I18nStrings>,
    /// Imported packs available for selection.
    custom_languages: Vec<I18nLanguagePack>,
    /// Built-in-first catalog followed by imported language labels.
    language_catalog: Vec<LanguageCatalogEntry>,
}

impl Global for I18nManager {}

impl Default for I18nManager {
    /// Creates an English manager without loading persisted custom packs.
    fn default() -> Self {
        Self::new_with_language_id(BUILTIN_LANGUAGE_EN_US_ID)
    }
}

impl I18nManager {
    /// Installs the configured UI language into GPUI's global state.
    #[allow(dead_code)]
    pub fn init(cx: &mut App) {
        let language_id = crate::config::read_app_preferences()
            .map(|preferences| preferences.default_language_id)
            .unwrap_or_else(|_| BUILTIN_LANGUAGE_EN_US_ID.into());
        Self::init_with_language_id(cx, &language_id);
    }

    /// Loads persisted packs and installs the requested language in GPUI global state.
    /// Unknown IDs leave English selected; pack-loading errors are logged.
    pub fn init_with_language_id(cx: &mut App, language_id: &str) {
        let mut manager = Self::new_with_language_id(BUILTIN_LANGUAGE_EN_US_ID);
        if let Ok(dirs) = VelinConfigDirs::from_system()
            && let Err(err) = manager.load_custom_languages_from_dirs(&dirs)
        {
            eprintln!("failed to load custom languages: {err}");
        }
        let _ = manager.set_language_by_id(language_id);
        cx.set_global(manager);
    }

    /// Creates a manager with a known language id, falling back to English.
    pub fn new_with_language_id(language_id: &str) -> Self {
        let current_language_id = if I18nStrings::for_language_id(language_id).is_some() {
            language_id
        } else {
            BUILTIN_LANGUAGE_EN_US_ID
        };
        Self {
            current_language_id: current_language_id.into(),
            strings: Arc::new(
                I18nStrings::for_language_id(current_language_id)
                    .unwrap_or_else(I18nStrings::en_us),
            ),
            custom_languages: Vec::new(),
            language_catalog: builtin_language_catalog(),
        }
    }

    /// Returns the identifier of the currently active UI language.
    pub fn current_language_id(&self) -> &str {
        &self.current_language_id
    }

    /// Returns the strings for the currently active UI language.
    pub fn strings(&self) -> &I18nStrings {
        &self.strings
    }

    /// Returns a shared snapshot of the active strings without copying each string.
    pub fn strings_arc(&self) -> Arc<I18nStrings> {
        self.strings.clone()
    }

    /// Returns all built-in and imported UI languages exposed in the menu.
    pub fn available_languages(&self) -> &[LanguageCatalogEntry] {
        &self.language_catalog
    }

    /// Activates a recognized ID, returning whether the selected ID changed.
    /// Unknown IDs return `false` without replacing strings; reselecting reloads them.
    pub fn set_language_by_id(&mut self, language_id: &str) -> bool {
        let strings = if let Some(strings) = I18nStrings::for_language_id(language_id) {
            strings
        } else if let Some(pack) = self
            .custom_languages
            .iter()
            .find(|pack| pack.id == language_id)
        {
            pack.strings.clone()
        } else {
            return false;
        };
        let changed = self.current_language_id != language_id;
        self.current_language_id = language_id.into();
        self.strings = Arc::new(strings);
        changed
    }

    /// Imports a user language pack, persists a normalized copy, and activates it.
    pub fn import_language_config(&mut self, path: impl AsRef<Path>) -> anyhow::Result<String> {
        let dirs = VelinConfigDirs::from_system()?;
        self.import_language_config_with_dirs(path, &dirs)
    }

    /// Normalizes, persists, registers, and selects a custom pack in the supplied root.
    fn import_language_config_with_dirs(
        &mut self,
        path: impl AsRef<Path>,
        dirs: &VelinConfigDirs,
    ) -> anyhow::Result<String> {
        let raw = read_json_or_jsonc(path.as_ref())?;
        let (pack, normalized) = custom_language_pack_from_value(raw)?;
        let file_name = format!("{}.json", sanitize_config_file_stem(&pack.id));
        let languages_dir = dirs.languages_dir();
        std::fs::create_dir_all(&languages_dir)?;
        std::fs::write(
            languages_dir.join(file_name),
            serde_json::to_string_pretty(&normalized)?,
        )?;
        let imported_id = pack.id.clone();
        self.upsert_custom_language(pack);
        self.set_language_by_id(&imported_id);
        Ok(imported_id)
    }

    /// Loads packs sorted by name/ID, logging and skipping invalid configuration files.
    fn load_custom_languages_from_dirs(&mut self, dirs: &VelinConfigDirs) -> anyhow::Result<()> {
        let languages_dir = dirs.languages_dir();
        if !languages_dir.exists() {
            return Ok(());
        }

        let mut loaded = Vec::new();
        for entry in std::fs::read_dir(&languages_dir)? {
            let path = entry?.path();
            if path.is_file() {
                match read_json_or_jsonc(&path).and_then(|value| {
                    custom_language_pack_from_value(value).map(|(pack, _normalized)| pack)
                }) {
                    Ok(pack) => loaded.push(pack),
                    Err(err) => eprintln!(
                        "skipping custom language config '{}': {err}",
                        path.display()
                    ),
                }
            }
        }
        loaded.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
        for pack in loaded {
            self.upsert_custom_language(pack);
        }
        Ok(())
    }

    /// Replaces a pack with the same ID or appends it, then rebuilds the catalog.
    fn upsert_custom_language(&mut self, pack: I18nLanguagePack) {
        if let Some(existing) = self
            .custom_languages
            .iter_mut()
            .find(|existing| existing.id == pack.id)
        {
            *existing = pack;
        } else {
            self.custom_languages.push(pack);
        }
        self.rebuild_language_catalog();
    }

    /// Rebuilds built-in-first selection labels from the loaded custom packs.
    fn rebuild_language_catalog(&mut self) {
        let mut catalog = builtin_language_catalog();
        catalog.extend(
            self.custom_languages
                .iter()
                .map(|pack| LanguageCatalogEntry {
                    id: pack.id.clone(),
                    name: pack.name.clone(),
                }),
        );
        self.language_catalog = catalog;
    }
}

/// Validates a custom ID and name, filters known keys, and resolves English fallbacks.
/// Returns the completed pack and its normalized partial JSON for persistence.
fn custom_language_pack_from_value(mut value: Value) -> anyhow::Result<(I18nLanguagePack, Value)> {
    prune_empty_json_values(&mut value);
    let Value::Object(object) = value else {
        bail!("language config must be a JSON object");
    };
    let object = object_without_empty_values(object);
    let id = required_string(&object, "id")?;
    if is_builtin_language_id(&id) {
        bail!("custom language id '{id}' would override a built-in language");
    }
    if !is_valid_custom_language_id(&id) {
        bail!("custom language id '{id}' contains unsupported characters");
    }
    let name = required_string(&object, "name")?;
    let mut normalized_object = Map::new();
    normalized_object.insert("id".into(), Value::String(id.clone()));
    normalized_object.insert("name".into(), Value::String(name));
    for key in ["author", "description", "version", "homepage", "license"] {
        if let Some(value) = object.get(key) {
            normalized_object.insert(key.into(), value.clone());
        }
    }
    if let Some(strings) = object.get("strings").and_then(Value::as_object) {
        let mut normalized_strings = Map::new();
        for key in I18N_STRING_KEYS {
            if let Some(value) = strings.get(*key) {
                normalized_strings.insert((*key).into(), value.clone());
            }
        }
        if !normalized_strings.is_empty() {
            normalized_object.insert("strings".into(), Value::Object(normalized_strings));
        }
    }
    let normalized = Value::Object(normalized_object);
    let pack = I18nLanguagePack::from_value(normalized.clone())
        .with_context(|| format!("failed to parse language config '{id}'"))?;
    Ok((pack, normalized))
}

/// Extracts a required trimmed nonblank string, reporting a field-specific error.
fn required_string(object: &Map<String, Value>, key: &str) -> anyhow::Result<String> {
    let Some(value) = object.get(key) else {
        bail!("missing required field '{key}'");
    };
    let Some(text) = value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    else {
        bail!("field '{key}' must be a non-empty string");
    };
    Ok(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::{I18nLanguagePack, I18nManager, I18nStrings, language_id_for_locale_preferences};
    use crate::config::VelinConfigDirs;
    use crate::theme::ThemeManager;

    #[test]
    fn built_in_chinese_strings_are_utf8() {
        let strings = I18nStrings::zh_cn();
        assert_eq!(strings.menu_file, "文件");
        assert_eq!(strings.menu_export, "导出");
        assert_eq!(strings.menu_language, "语言");
        assert_eq!(strings.save_failed_title, "保存失败");
        assert_eq!(strings.export_failed_title, "导出失败");
        assert_eq!(strings.view_mode_switch_to_source, "切换到源码");
        assert_eq!(strings.context_menu_insert, "插入");
        assert_eq!(strings.table_insert_title, "插入表格");
        assert_eq!(strings.image_loading_without_alt, "正在加载图片...");
        assert_eq!(strings.preferences_image_paste_picgo, "使用 PicGo");
        assert_eq!(strings.image_paste_picgo_waiting, "等待图床链接返回...");
        assert_eq!(strings.preferences_picgo_available, "PicGo Server 可用");
        assert_eq!(strings.preferences_associate_formats, "关联格式");
        assert_eq!(
            strings.preferences_file_associations,
            "Markdown 文件关联（.md）"
        );
        assert_eq!(
            strings.preferences_file_associations_associated,
            "已关联到 Velin。"
        );
        assert_eq!(
            strings.help_check_updates_message,
            "正在检查 Velin 的最新版本..."
        );
        assert_eq!(strings.update_open_release, "前往下载");
        assert_eq!(strings.help_about_github_label, "GitHub");
        assert_eq!(
            strings.help_about_star_message,
            "如果本项目对您有帮助，那不妨给本项目一颗 Star⭐，十分感谢！"
        );
    }

    #[test]
    fn manager_switches_builtin_languages() {
        let mut manager = I18nManager::default();
        assert_eq!(manager.current_language_id(), "en-US");
        assert_eq!(manager.strings().menu_file, "File");
        assert_eq!(manager.strings().menu_export, "Export");
        assert_eq!(manager.strings().preferences_nav_settings, "Settings");
        assert_eq!(
            manager.strings().preferences_associate_formats,
            "Associate Formats"
        );
        assert_eq!(
            manager.strings().preferences_file_associations,
            "Markdown File Association (.md)"
        );
        assert_eq!(
            manager.strings().update_status_ready,
            "Update to {version} and Restart"
        );

        assert!(manager.set_language_by_id("zh-CN"));
        assert_eq!(manager.current_language_id(), "zh-CN");
        assert_eq!(manager.strings().menu_file, "文件");
        assert_eq!(manager.strings().menu_export, "导出");
        assert!(!manager.set_language_by_id("zh-CN"));
        assert!(!manager.set_language_by_id("missing"));
    }

    #[test]
    fn language_catalog_contains_builtin_languages() {
        let manager = I18nManager::default();
        let ids = manager
            .available_languages()
            .iter()
            .map(|entry| (entry.id.as_str(), entry.name.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            vec![
                ("zh-CN", "简体中文"),
                ("en-US", "English"),
                ("de-DE", "Deutsch")
            ]
        );
    }

    #[test]
    fn manager_can_be_constructed_with_known_language() {
        let manager = I18nManager::new_with_language_id("zh-CN");
        assert_eq!(manager.current_language_id(), "zh-CN");
        assert_eq!(manager.strings().menu_file, "文件");

        let fallback = I18nManager::new_with_language_id("missing");
        assert_eq!(fallback.current_language_id(), "en-US");
        assert_eq!(fallback.strings().menu_file, "File");
    }

    #[test]
    fn theme_switch_does_not_modify_selected_language() {
        let mut theme_manager = ThemeManager::default();
        let mut i18n_manager = I18nManager::new_with_language_id("zh-CN");

        assert!(theme_manager.set_theme_by_id("velin"));
        assert!(!i18n_manager.set_language_by_id("missing"));

        assert_eq!(theme_manager.current_theme_id(), "velin");
        assert_eq!(i18n_manager.current_language_id(), "zh-CN");
        assert_eq!(i18n_manager.strings().menu_file, "文件");
    }

    #[test]
    fn locale_preferences_map_to_builtin_languages() {
        assert_eq!(language_id_for_locale_preferences(["zh-CN"]), "zh-CN");
        assert_eq!(language_id_for_locale_preferences(["de-DE"]), "de-DE");
        assert_eq!(language_id_for_locale_preferences(["de_AT.UTF-8"]), "de-DE");
        assert_eq!(language_id_for_locale_preferences(["zh-HK"]), "zh-CN");
        assert_eq!(language_id_for_locale_preferences(["zh-Hant-TW"]), "zh-CN");
        assert_eq!(language_id_for_locale_preferences(["zh_SG.UTF-8"]), "zh-CN");
        assert_eq!(language_id_for_locale_preferences(["en-US"]), "en-US");
        assert_eq!(language_id_for_locale_preferences(["en_GB.UTF-8"]), "en-US");
        assert_eq!(
            language_id_for_locale_preferences(["fr-FR", "zh-CN"]),
            "zh-CN"
        );
        assert_eq!(
            language_id_for_locale_preferences(Vec::<&str>::new()),
            "en-US"
        );
        assert_eq!(language_id_for_locale_preferences(["fr-FR"]), "en-US");
        assert_eq!(language_id_for_locale_preferences(["!!!"]), "en-US");
    }

    #[test]
    fn imports_jsonc_language_pack_and_persists_normalized_json() {
        let root = std::env::temp_dir().join(format!("velin-i18n-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp root should be created");
        let source = root.join("language.jsonc");
        std::fs::write(
            &source,
            r#"{
                // Required metadata.
                "id": "ja-JP",
                "name": "日本語",
                "author": "",
                "strings": {
                    "menu_file": "ファイル",
                    "menu_export": ""
                }
            }"#,
        )
        .expect("language config should be written");

        let dirs = VelinConfigDirs::from_root(&root);
        let mut manager = I18nManager::default();
        let imported_id = manager
            .import_language_config_with_dirs(&source, &dirs)
            .expect("language config should import");

        assert_eq!(imported_id, "ja-JP");
        assert_eq!(manager.current_language_id(), "ja-JP");
        assert_eq!(manager.strings().menu_file, "ファイル");
        assert_eq!(manager.strings().menu_export, "Export");
        assert!(
            manager
                .available_languages()
                .iter()
                .any(|entry| entry.id == "ja-JP" && entry.name == "日本語")
        );

        let normalized = std::fs::read_to_string(dirs.languages_dir().join("ja-JP.json"))
            .expect("normalized language config should exist");
        assert!(normalized.contains("\"menu_file\": \"ファイル\""));
        assert!(!normalized.contains("menu_export"));
        assert!(!normalized.contains("author"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn custom_language_cannot_override_builtin_language_id() {
        let root = std::env::temp_dir().join(format!("velin-i18n-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp root should be created");
        let source = root.join("language.json");
        std::fs::write(
            &source,
            r#"{
                "id": "en-US",
                "name": "Override",
                "strings": { "menu_file": "Override" }
            }"#,
        )
        .expect("language config should be written");

        let dirs = VelinConfigDirs::from_root(&root);
        let mut manager = I18nManager::default();
        let err = manager
            .import_language_config_with_dirs(&source, &dirs)
            .expect_err("built-in language ids should be rejected");
        assert!(err.to_string().contains("built-in language"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn language_pack_json_falls_back_for_missing_strings() {
        let pack = I18nLanguagePack::from_json(
            r#"{
                "id": "zh-CN",
                "name": "简体中文",
                "strings": {
                    "menu_file": "文件菜单",
                    "unsaved_changes_hint": "legacy hint",
                    "drop_replace_hint": "legacy hint",
                    "unknown_field": "ignored"
                }
            }"#,
        )
        .expect("language pack should load");

        assert_eq!(pack.id, "zh-CN");
        assert_eq!(pack.strings.preferences_image_paste_picgo, "使用 PicGo");
        assert_eq!(
            pack.strings.image_paste_picgo_waiting,
            "等待图床链接返回..."
        );
        assert_eq!(pack.name, "简体中文");
        assert_eq!(pack.strings.menu_file, "文件菜单");
        assert_eq!(pack.strings.menu_export, "导出");
        assert_eq!(pack.strings.info_dialog_ok, "确定");
        assert_eq!(pack.strings.preferences_nav_settings, "设置");
        assert_eq!(pack.strings.preferences_associate_formats, "关联格式");
        assert_eq!(pack.strings.update_status_ready, "更新至 {version} 并重启");
        assert_eq!(pack.strings.update_open_release, "前往下载");
        assert_eq!(pack.strings.help_about_github_label, "GitHub");
        assert_eq!(
            pack.strings.help_about_star_message,
            "如果本项目对您有帮助，那不妨给本项目一颗 Star⭐，十分感谢！"
        );
    }

    #[test]
    fn unknown_language_pack_falls_back_to_english_strings() {
        let pack = I18nLanguagePack::from_json(
            r#"{
                "id": "fr-FR",
                "strings": {
                    "menu_file": "Fichier"
                }
            }"#,
        )
        .expect("language pack should load");

        assert_eq!(pack.id, "fr-FR");
        assert_eq!(pack.name, "fr-FR");
        assert_eq!(pack.strings.menu_file, "Fichier");
        assert_eq!(
            pack.strings.preferences_associate_formats,
            "Associate Formats"
        );
        assert_eq!(pack.strings.menu_export, "Export");
        assert_eq!(pack.strings.info_dialog_ok, "OK");
        assert_eq!(pack.strings.update_open_release, "Open Releases");
        assert_eq!(pack.strings.menu_open_recent_file, "Open Recent File");
        assert_eq!(pack.strings.menu_no_recent_files, "No Recent Files");
        assert_eq!(
            pack.strings.recent_file_missing_title,
            "Recent File Missing"
        );
        assert_eq!(pack.strings.help_about_github_label, "GitHub");
        assert_eq!(
            pack.strings.help_about_star_message,
            "If this project helps you, consider giving it a Star⭐. Thank you!"
        );
    }

    #[test]
    fn file_association_strings_support_custom_overrides_and_fallbacks() {
        let pack = I18nLanguagePack::from_json(
            r#"{
                "id": "custom",
                "strings": {
                    "preferences_associate_formats": "Connect Markdown",
                    "preferences_file_associations_pending": ""
                }
            }"#,
        )
        .unwrap();
        let defaults = I18nStrings::en_us();
        assert_eq!(
            pack.strings.preferences_associate_formats,
            "Connect Markdown"
        );
        assert_eq!(
            pack.strings.preferences_file_associations,
            defaults.preferences_file_associations
        );
        assert_eq!(
            pack.strings.preferences_file_associations_checking,
            defaults.preferences_file_associations_checking
        );
        assert_eq!(
            pack.strings.preferences_file_associations_associated,
            defaults.preferences_file_associations_associated
        );
        assert_eq!(
            pack.strings.preferences_file_associations_pending,
            defaults.preferences_file_associations_pending
        );
        assert_eq!(
            pack.strings.preferences_file_associations_failed,
            defaults.preferences_file_associations_failed
        );
        for key in super::I18N_STRING_KEYS.iter().filter(|key| {
            key.starts_with("preferences_file_associations")
                || **key == "preferences_associate_formats"
        }) {
            assert!(
                include_str!("../../assets/custom-language.example.jsonc")
                    .contains(&format!("\"{key}\""))
            );
        }
    }
}
