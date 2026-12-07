//! HTML document generation for Markdown export.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use base64::{Engine as _, engine::general_purpose};
use gpui::{Hsla, Rgba};
use pulldown_cmark::{
    CowStr, Event, LinkType, Options, Parser, Tag, TagEnd, TextMergeStream, html,
};

use crate::components::{
    CodeHighlightClass, MermaidPalette, code_highlight_color, highlight_code_block,
    inline_math_font_size, is_dangerous_url, is_mermaid_closing_fence, parse_display_math_source,
    parse_html_image_block, parse_mermaid_fence_source, parse_mermaid_fence_start,
    render_latex_to_svg, render_mermaid_to_svg, resolve_local_image_path,
    sanitize_html_for_export_with_image_src, sanitize_html_tag_for_export, strip_front_matter,
    wiki_link_file_target,
};
use crate::export::options::PdfExportOptions;
use crate::fonts::{FontCatalog, FontPreferences, FontSettings};
use crate::net;
use crate::theme::{FontWeightDef, Theme};

/// Content-Security-Policy of every exported page (HTML, PDF, print). The
/// sanitizer misses HTML in paragraphs, `javascript:` links and entity
/// tricks; a page that runs no script makes all of them harmless, in the
/// user's browser and in the headless Chromium that prints the PDF.
/// Images, fonts, styles and embeds load as before.
pub(crate) const EXPORT_CONTENT_SECURITY_POLICY: &str = "default-src * data: blob: file: 'unsafe-inline'; script-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'";

/// Builds a full HTML document with embedded CSS derived from the active theme.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn render_html(markdown: &str, theme: &Theme, title: &str) -> String {
    render_html_with_base_dir(markdown, theme, title, None)
}

/// Builds export HTML and resolves local Markdown image paths relative to the source document.
pub(crate) fn render_html_with_base_dir(
    markdown: &str,
    theme: &Theme,
    title: &str,
    base_dir: Option<&Path>,
) -> String {
    render_html_with_base_dir_and_fonts(markdown, theme, title, base_dir, &default_font_settings())
}

/// Builds standalone HTML with caller-selected fonts and embedded local images.
pub(crate) fn render_html_with_base_dir_and_fonts(
    markdown: &str,
    theme: &Theme,
    title: &str,
    base_dir: Option<&Path>,
    fonts: &FontSettings,
) -> String {
    render_html_document(
        markdown,
        theme,
        title,
        base_dir,
        &theme_css(theme, fonts),
        false,
    )
}

/// Semantic HTML without any CSS, for pasting into other tools or styling
/// elsewhere.
pub(crate) fn render_html_without_styles(
    markdown: &str,
    theme: &Theme,
    title: &str,
    base_dir: Option<&Path>,
) -> String {
    render_html_document(markdown, theme, title, base_dir, "", false)
        .replace("<style>\n\n</style>\n", "")
}

/// Builds print-layout HTML for Chromium using the supplied fonts and image base.
pub(crate) fn render_chromium_pdf_html_with_base_dir_and_fonts(
    markdown: &str,
    theme: &Theme,
    title: &str,
    base_dir: Option<&Path>,
    fonts: &FontSettings,
    options: &PdfExportOptions,
) -> String {
    render_html_document(
        markdown,
        theme,
        title,
        base_dir,
        &chromium_pdf_theme_css(theme, fonts, options),
        // Paper cannot be clicked: folded callouts print open.
        true,
    )
}

/// Wraps rendered Markdown in a complete document with escaped title and CSS.
fn render_html_document(
    markdown: &str,
    theme: &Theme,
    title: &str,
    base_dir: Option<&Path>,
    css: &str,
    open_folds: bool,
) -> String {
    let document_lang = if contains_tibetan_text(markdown) || contains_tibetan_text(title) {
        "bo"
    } else {
        "en"
    };
    let body = render_browser_html_body(markdown, theme, base_dir, open_folds);

    format!(
        "<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"{}\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>\n{}\n</style>\n</head>\n<body>\n<main class=\"vlt-document\" id=\"write\">\n{}</main>\n</body>\n</html>\n",
        document_lang,
        EXPORT_CONTENT_SECURITY_POLICY,
        escape_html(title),
        css,
        body,
    )
}

/// Enables the extended Markdown syntax supported by export.
fn markdown_options() -> Options {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    // No `ENABLE_GFM`: it only knows the five GitHub alerts, without fold
    // markers or titles. `rewrite_callouts` handles every callout instead.
    options.insert(Options::ENABLE_WIKILINKS);
    options
}

/// Rewrites editor-specific content before pulldown-cmark emits HTML.
fn render_browser_html_body(
    markdown: &str,
    theme: &Theme,
    base_dir: Option<&Path>,
    open_folds: bool,
) -> String {
    let root = crate::components::markdown::image::typora_root_url(markdown, base_dir);
    let root = root.as_deref();
    // Front matter is document metadata, not content.
    let markdown = strip_front_matter(markdown);
    // HTML made here (formulas, diagrams, already sanitized blocks) waits
    // behind placeholders; every other piece of HTML the parser finds came
    // from the document and is sanitized after parsing.
    let trusted = TrustedHtml::new();
    let rewritten = rewrite_visible_comment_blocks(markdown, &trusted);
    let rewritten = rewrite_unsafe_html_blocks(&rewritten, base_dir, root, &trusted);
    let rewritten = rewrite_display_math_blocks(&rewritten, theme, &trusted);
    let rewritten = rewrite_inline_math(&rewritten, theme, &trusted);
    let rewritten = rewrite_mermaid_blocks(&rewritten, theme, &trusted);
    let parser = Parser::new_ext(&rewritten, markdown_options())
        .map(|event| rewrite_local_image_event(event, base_dir, root))
        .map(rewrite_wiki_link_event);
    let events = TextMergeStream::new(parser).collect::<Vec<_>>();
    let events = sanitize_document_html(events, &trusted, base_dir, root);
    let events = rewrite_callouts(events, &escaped_quote_headers(&rewritten), open_folds);
    let events = highlight_code_blocks(events);
    let (events, headings) = assign_heading_ids(events);
    let mut body = String::new();
    html::push_html(
        &mut body,
        insert_table_of_contents(events, &headings).into_iter(),
    );
    body
}

/// HTML the exporter generated itself, held back while the document is
/// parsed: the Markdown carries `<!--vlt-trusted:NONCE:N-->` instead, and
/// only these placeholders are put back unsanitized. The nonce is random
/// per export, so a document cannot name one.
struct TrustedHtml {
    prefix: String,
    chunks: std::cell::RefCell<Vec<String>>,
}

impl TrustedHtml {
    fn new() -> Self {
        Self {
            prefix: format!("vlt-trusted:{}:", uuid::Uuid::new_v4().simple()),
            chunks: Default::default(),
        }
    }

    /// Stores `html` and returns its placeholder.
    fn hold(&self, html: String) -> String {
        let mut chunks = self.chunks.borrow_mut();
        chunks.push(html);
        format!("<!--{}{}-->", self.prefix, chunks.len() - 1)
    }

    /// The HTML behind `placeholder`, if it is exactly one.
    fn get(&self, placeholder: &str) -> Option<String> {
        let index = placeholder
            .trim()
            .strip_prefix("<!--")?
            .strip_suffix("-->")?
            .strip_prefix(&self.prefix)?
            .parse::<usize>()
            .ok()?;
        self.chunks.borrow().get(index).cloned()
    }

    /// `html` with every placeholder in it (raw or escaped by a sanitizer)
    /// replaced by what it holds.
    fn restore(&self, html: &str) -> String {
        if !html.contains(&self.prefix) {
            return html.to_string();
        }
        let mut restored = html.to_string();
        for (index, chunk) in self.chunks.borrow().iter().enumerate().rev() {
            let id = format!("{}{index}", self.prefix);
            for placeholder in [format!("<!--{id}-->"), format!("&lt;!--{id}--&gt;")] {
                restored = restored.replace(&placeholder, chunk);
            }
        }
        restored
    }
}

/// Sanitizes the HTML that came from the document, wherever the parser
/// found it: HTML blocks in lists and quotes, inline tags in paragraphs,
/// and link and image URLs. Placeholders get their trusted HTML back.
fn sanitize_document_html<'a>(
    events: Vec<Event<'a>>,
    trusted: &TrustedHtml,
    base_dir: Option<&Path>,
    root: Option<&Path>,
) -> Vec<Event<'a>> {
    let sanitize_block = |raw: &str| {
        trusted.restore(&sanitize_html_for_export_with_image_src(raw, &|src| {
            local_image_data_uri(src, base_dir, root).unwrap_or_else(|| src.to_string())
        }))
    };
    let mut output = Vec::with_capacity(events.len());
    // Consecutive HTML events of one block, sanitized together so that a
    // tag opened on one line and closed on another stays one element.
    let mut block = String::new();
    let flush = |block: &mut String, output: &mut Vec<Event<'a>>| {
        if !block.is_empty() {
            output.push(Event::Html(sanitize_block(block).into()));
            block.clear();
        }
    };
    for event in events {
        match event {
            Event::Html(html) => match trusted.get(&html) {
                Some(held) => {
                    flush(&mut block, &mut output);
                    output.push(Event::Html(format!("{held}\n").into()));
                }
                None => block.push_str(&html),
            },
            event => {
                flush(&mut block, &mut output);
                output.push(match event {
                    Event::InlineHtml(html) => Event::InlineHtml(
                        trusted
                            .get(&html)
                            .unwrap_or_else(|| sanitize_html_tag_for_export(&html))
                            .into(),
                    ),
                    Event::Start(Tag::Link {
                        link_type,
                        dest_url,
                        title,
                        id,
                    }) => Event::Start(Tag::Link {
                        link_type,
                        dest_url: safe_url(dest_url, false),
                        title,
                        id,
                    }),
                    Event::Start(Tag::Image {
                        link_type,
                        dest_url,
                        title,
                        id,
                    }) => Event::Start(Tag::Image {
                        link_type,
                        dest_url: safe_url(dest_url, true),
                        title,
                        id,
                    }),
                    event => event,
                });
            }
        }
    }
    flush(&mut block, &mut output);
    output
}

/// `url` unless it could run script (`javascript:`, `data:text/html`, …).
fn safe_url(url: CowStr<'_>, is_image: bool) -> CowStr<'_> {
    if is_dangerous_url(&url, is_image) {
        CowStr::Borrowed("")
    } else {
        url
    }
}

/// Indices (in document order) of block quotes whose first line looks like
/// a callout header but is escaped (`> \\[!note]`), as the editor writes a
/// plain quote starting with `[!word]`. After parsing, the backslash is gone.
fn escaped_quote_headers(markdown: &str) -> HashSet<usize> {
    let mut escaped = HashSet::new();
    let mut quotes = 0usize;
    let mut events = Parser::new_ext(markdown, markdown_options())
        .into_offset_iter()
        .peekable();
    while let Some((event, _)) = events.next() {
        if !matches!(event, Event::Start(Tag::BlockQuote(_))) {
            continue;
        }
        let index = quotes;
        quotes += 1;
        if !matches!(events.peek(), Some((Event::Start(Tag::Paragraph), _))) {
            continue;
        }
        events.next();
        if let Some((Event::Text(_), range)) = events.peek()
            && (markdown[..range.start].ends_with('\\')
                || markdown[range.start..].starts_with('\\'))
        {
            escaped.insert(index);
        }
    }
    escaped
}

/// Turns block quotes that start with a callout header (`[!type]`, with an
/// optional `+`/`-` fold marker and title, recognized like the editor does)
/// into `blockquote.markdown-alert-*` callouts, or `details` for foldable
/// ones; `open_folds` opens every fold (print and PDF).
fn rewrite_callouts<'a>(
    events: Vec<Event<'a>>,
    escaped: &HashSet<usize>,
    open_folds: bool,
) -> Vec<Event<'a>> {
    use crate::components::{CalloutFold, CalloutVariant};

    let mut output = Vec::with_capacity(events.len());
    // Per open block quote: the closing tag replacing its end, if a callout.
    let mut closers: Vec<Option<&'static str>> = Vec::new();
    let mut quotes = 0usize;
    let mut index = 0usize;
    while index < events.len() {
        match &events[index] {
            Event::Start(Tag::BlockQuote(_)) => {
                let quote = quotes;
                quotes += 1;
                let header = match (events.get(index + 1), events.get(index + 2)) {
                    (Some(Event::Start(Tag::Paragraph)), Some(Event::Text(text)))
                        if !escaped.contains(&quote) =>
                    {
                        CalloutVariant::parse_header_line(text)
                    }
                    _ => None,
                };
                let Some((variant, marker, fold, title)) = header else {
                    closers.push(None);
                    output.push(events[index].clone());
                    index += 1;
                    continue;
                };
                // The title: the header text after the marker and the inline
                // events up to the end of the header line.
                let mut title_events = vec![Event::Text(title.into())];
                let mut cursor = index + 3;
                while let Some(event) = events.get(cursor) {
                    if matches!(
                        event,
                        Event::SoftBreak | Event::HardBreak | Event::End(TagEnd::Paragraph)
                    ) {
                        break;
                    }
                    title_events.push(match event {
                        // Raw HTML in a title stays text.
                        Event::Html(html) | Event::InlineHtml(html) => Event::Text(html.clone()),
                        other => other.clone(),
                    });
                    cursor += 1;
                }
                let mut title_html = String::new();
                html::push_html(&mut title_html, title_events.into_iter());
                if title_html.trim().is_empty() {
                    title_html = escape_html(&variant.display_label(Some(&marker)));
                }
                let family = variant.color_family().marker().to_ascii_lowercase();
                let data_callout = escape_html(&marker.to_lowercase());
                let classes = format!("markdown-alert markdown-alert-{family}");
                let (open, closer) = match fold {
                    Some(fold) => {
                        let open = if open_folds || fold == CalloutFold::Open {
                            " open"
                        } else {
                            ""
                        };
                        (
                            format!(
                                "<details class=\"{classes}\" data-callout=\"{data_callout}\"{open}>\n<summary class=\"markdown-alert-title\">{title_html}</summary>\n"
                            ),
                            "</details>\n",
                        )
                    }
                    None => (
                        format!(
                            "<blockquote class=\"{classes}\" data-callout=\"{data_callout}\">\n<p class=\"markdown-alert-title\">{title_html}</p>\n"
                        ),
                        "</blockquote>\n",
                    ),
                };
                output.push(Event::Html(open.into()));
                closers.push(Some(closer));
                // The rest of the first paragraph is the body's first one.
                match events.get(cursor) {
                    Some(Event::End(TagEnd::Paragraph)) => index = cursor + 1,
                    Some(_) => {
                        output.push(Event::Start(Tag::Paragraph));
                        index = cursor + 1;
                    }
                    None => index = cursor,
                }
                continue;
            }
            Event::End(TagEnd::BlockQuote(_)) => match closers.pop().flatten() {
                Some(closer) => output.push(Event::Html(closer.into())),
                None => output.push(events[index].clone()),
            },
            event => output.push(event.clone()),
        }
        index += 1;
    }
    output
}

/// Replaces fenced code blocks in a supported language with markup whose
/// tokens carry `vlt-syn-*` classes coloured by the theme. Unknown languages,
/// plain-text fences and builds without tree-sitter grammars keep
/// pulldown-cmark's plain `<pre><code>` output.
fn highlight_code_blocks(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    let mut output = Vec::with_capacity(events.len());
    let mut events = events.into_iter();
    while let Some(event) = events.next() {
        let Event::Start(Tag::CodeBlock(pulldown_cmark::CodeBlockKind::Fenced(info))) = event
        else {
            output.push(event);
            continue;
        };

        let mut block = vec![Event::Start(Tag::CodeBlock(
            pulldown_cmark::CodeBlockKind::Fenced(info.clone()),
        ))];
        let mut source = String::new();
        for inner in events.by_ref() {
            let is_end = matches!(inner, Event::End(TagEnd::CodeBlock));
            if let Event::Text(text) = &inner {
                source.push_str(text);
            }
            block.push(inner);
            if is_end {
                break;
            }
        }

        let language = info.split(' ').next().unwrap_or_default();
        match highlighted_code_block_html(language, &source) {
            Some(html) => output.push(Event::Html(CowStr::from(html))),
            None => output.extend(block),
        }
    }
    output
}

fn highlighted_code_block_html(language: &str, source: &str) -> Option<String> {
    if language.is_empty() {
        return None;
    }
    let result = highlight_code_block(Some(language), source)?;
    if result.spans.is_empty() {
        return None;
    }

    let mut html = format!("<pre><code class=\"language-{}\">", escape_html(language));
    let mut cursor = 0usize;
    for span in &result.spans {
        let (Some(gap), Some(token)) = (
            source.get(cursor..span.range.start),
            source.get(span.range.clone()),
        ) else {
            continue;
        };
        html.push_str(&escape_html(gap));
        html.push_str(&format!(
            "<span class=\"vlt-syn-{}\">{}</span>",
            syntax_class_name(span.class),
            escape_html(token)
        ));
        cursor = span.range.end;
    }
    html.push_str(&escape_html(source.get(cursor..).unwrap_or_default()));
    html.push_str("</code></pre>\n");
    Some(html)
}

const SYNTAX_CLASSES: [CodeHighlightClass; 11] = [
    CodeHighlightClass::Comment,
    CodeHighlightClass::Keyword,
    CodeHighlightClass::String,
    CodeHighlightClass::Number,
    CodeHighlightClass::Type,
    CodeHighlightClass::Function,
    CodeHighlightClass::Constant,
    CodeHighlightClass::Variable,
    CodeHighlightClass::Property,
    CodeHighlightClass::Operator,
    CodeHighlightClass::Punctuation,
];

fn syntax_class_name(class: CodeHighlightClass) -> &'static str {
    match class {
        CodeHighlightClass::Comment => "comment",
        CodeHighlightClass::Keyword => "keyword",
        CodeHighlightClass::String => "string",
        CodeHighlightClass::Number => "number",
        CodeHighlightClass::Type => "type",
        CodeHighlightClass::Function => "function",
        CodeHighlightClass::Constant => "constant",
        CodeHighlightClass::Variable => "variable",
        CodeHighlightClass::Property => "property",
        CodeHighlightClass::Operator => "operator",
        CodeHighlightClass::Punctuation => "punctuation",
    }
}

/// Token colours for highlighted code, taken from the same theme slots the
/// editor uses for its code blocks.
fn syntax_highlight_css(theme: &Theme) -> String {
    let mut css = String::new();
    for class in SYNTAX_CLASSES {
        css.push_str(&format!(
            ".vlt-syn-{} {{ color: {}; }}\n",
            syntax_class_name(class),
            css_color(code_highlight_color(&theme.colors, class))
        ));
    }
    css
}

/// Heading level, plain text and the anchor id assigned to it.
type HeadingAnchor = (u8, String, String);

/// Gives every heading a GitHub-style slug id (duplicates get `-1`, `-2`, …)
/// so in-document `[link](#heading)` references resolve in the export.
fn assign_heading_ids(mut events: Vec<Event<'_>>) -> (Vec<Event<'_>>, Vec<HeadingAnchor>) {
    let mut headings = Vec::new();
    let mut used_slugs = HashMap::<String, usize>::new();
    for index in 0..events.len() {
        let Event::Start(Tag::Heading { level, .. }) = &events[index] else {
            continue;
        };
        let level = *level as u8;
        let mut text = String::new();
        for event in &events[index + 1..] {
            match event {
                Event::End(TagEnd::Heading(_)) => break,
                Event::Text(value) | Event::Code(value) => text.push_str(value),
                _ => {}
            }
        }

        if let Event::Start(Tag::Heading { id, .. }) = &mut events[index] {
            let anchor = match id {
                Some(existing) => existing.to_string(),
                None => {
                    let anchor = unique_heading_slug(&text, &mut used_slugs);
                    *id = Some(CowStr::from(anchor.clone()));
                    anchor
                }
            };
            headings.push((level, text, anchor));
        }
    }
    (events, headings)
}

/// Replaces standalone `[TOC]` paragraphs with a nested list of links to the
/// headings, reusing the ids from [`assign_heading_ids`].
fn insert_table_of_contents<'a>(
    mut events: Vec<Event<'a>>,
    headings: &[HeadingAnchor],
) -> Vec<Event<'a>> {
    let toc_positions = events
        .windows(3)
        .enumerate()
        .filter(|(_, window)| {
            matches!(
                window,
                [
                    Event::Start(Tag::Paragraph),
                    Event::Text(text),
                    Event::End(TagEnd::Paragraph),
                ] if text.trim().eq_ignore_ascii_case("[toc]")
            )
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    if toc_positions.is_empty() {
        return events;
    }

    let toc_html = table_of_contents_html(headings);
    for position in toc_positions.into_iter().rev() {
        events.splice(
            position..position + 3,
            [Event::Html(CowStr::from(toc_html.clone()))],
        );
    }
    events
}

fn unique_heading_slug(text: &str, used: &mut HashMap<String, usize>) -> String {
    let mut slug = String::new();
    for ch in text.trim().chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            slug.push(ch);
        } else if ch.is_whitespace() {
            slug.push('-');
        }
    }
    if slug.is_empty() {
        slug.push_str("section");
    }

    // `used` holds every emitted id, mapped to the next suffix to try when the
    // same base slug comes up again. Checking emitted ids keeps a literal
    // "Intro 1" heading from colliding with the second "Intro".
    let mut suffix = used.get(&slug).copied().unwrap_or(0);
    let unique = loop {
        let candidate = if suffix == 0 {
            slug.clone()
        } else {
            format!("{slug}-{suffix}")
        };
        if !used.contains_key(&candidate) {
            break candidate;
        }
        suffix += 1;
    };
    used.insert(slug, suffix + 1);
    used.entry(unique.clone()).or_insert(1);
    unique
}

fn table_of_contents_html(headings: &[HeadingAnchor]) -> String {
    let mut html = String::from("<nav class=\"vlt-toc\">\n");
    let base_level = headings.iter().map(|(level, ..)| *level).min().unwrap_or(1);
    let mut open_lists = 0usize;
    for (level, text, anchor) in headings {
        // Clamp skipped levels (H1 -> H3) to one nesting step so every nested
        // list sits inside a list item.
        let depth = (usize::from(level - base_level) + 1).min(open_lists + 1);
        if depth > open_lists {
            html.push_str(if open_lists == 0 {
                "<ul>\n"
            } else {
                "\n<ul>\n"
            });
            open_lists += 1;
        } else {
            html.push_str("</li>\n");
            while open_lists > depth {
                html.push_str("</ul>\n</li>\n");
                open_lists -= 1;
            }
        }
        html.push_str(&format!(
            "<li><a href=\"#{}\">{}</a>",
            escape_html(anchor),
            escape_html(text)
        ));
    }
    if open_lists > 0 {
        html.push_str("</li>\n");
        while open_lists > 1 {
            html.push_str("</ul>\n</li>\n");
            open_lists -= 1;
        }
        html.push_str("</ul>\n");
    }
    html.push_str("</nav>\n");
    html
}

/// Converts root HTML comments to visible, escaped preformatted text.
fn rewrite_visible_comment_blocks(markdown: &str, trusted: &TrustedHtml) -> String {
    let lines = markdown.split('\n').collect::<Vec<_>>();
    let mut rewritten = Vec::with_capacity(lines.len());
    let mut index = 0usize;
    let mut active_fence: Option<(char, usize)> = None;

    while index < lines.len() {
        let line = lines[index];
        if let Some((marker, run_len)) = active_fence {
            rewritten.push(line.to_string());
            if is_closing_fence(line, marker, run_len) {
                active_fence = None;
            }
            index += 1;
            continue;
        }

        if let Some(fence) = opening_fence(line) {
            active_fence = Some(fence);
            rewritten.push(line.to_string());
            index += 1;
            continue;
        }

        if !is_root_comment_start(line) {
            rewritten.push(line.to_string());
            index += 1;
            continue;
        }

        let start = index;
        let mut end = index;
        while end < lines.len() && !lines[end].contains("-->") {
            end += 1;
        }

        if end >= lines.len() {
            rewritten.push(line.to_string());
            index += 1;
            continue;
        }

        let raw_comment = lines[start..=end].join("\n");
        rewritten.push(trusted.hold(format!(
            "<pre class=\"vlt-comment\">{}</pre>",
            escape_html(&raw_comment)
        )));
        index = end + 1;
    }

    rewritten.join("\n")
}

/// Rewrites inline math and scripts outside fenced code blocks.
fn rewrite_inline_math(markdown: &str, theme: &Theme, trusted: &TrustedHtml) -> String {
    let mut rewritten = Vec::new();
    let mut active_fence: Option<(char, usize)> = None;
    for line in markdown.split('\n') {
        if let Some((marker, run_len)) = active_fence {
            rewritten.push(line.to_string());
            if is_closing_fence(line, marker, run_len) {
                active_fence = None;
            }
            continue;
        }

        if let Some(fence) = opening_fence(line) {
            active_fence = Some(fence);
            rewritten.push(line.to_string());
            continue;
        }

        rewritten.push(rewrite_inline_math_line(line, theme, trusted));
    }

    rewritten.join("\n")
}

/// Renders one line's inline formulas and scripts, preserving code spans.
fn rewrite_inline_math_line(line: &str, theme: &Theme, trusted: &TrustedHtml) -> String {
    let mut output = String::with_capacity(line.len());
    let mut index = 0usize;
    while index < line.len() {
        if line[index..].starts_with('`') {
            let run_len = line[index..]
                .bytes()
                .take_while(|byte| *byte == b'`')
                .count();
            if let Some(close) = find_backtick_run(line, index + run_len, run_len) {
                output.push_str(&line[index..close + run_len]);
                index = close + run_len;
                continue;
            }
        }

        if let Some((end, body)) = locate_inline_dollar_math_source(line, index)
            .or_else(|| locate_inline_paren_math_source(line, index))
        {
            match render_latex_to_svg(
                &body,
                theme.colors.text_default,
                inline_math_font_size(theme.typography.text_size),
                crate::components::MathMode::Inline,
            ) {
                Ok(svg) => output.push_str(
                    &trusted.hold(format!("<span class=\"vlt-inline-math\">{svg}</span>")),
                ),
                Err(_) => output.push_str(&escape_html(&line[index..end])),
            }
            index = end;
            continue;
        }

        if let Some((end, body, tag)) = locate_inline_script_source(line, index) {
            output.push_str(&format!("<{tag}>{}</{tag}>", escape_html(&body)));
            index = end;
            continue;
        }

        // pulldown-cmark has no `==highlight==` extension; emit inline `<mark>`
        // tags and keep the body as Markdown so nested emphasis still renders.
        if let Some((end, body)) = locate_inline_highlight_source(line, index) {
            output.push_str("<mark>");
            output.push_str(&rewrite_inline_math_line(body, theme, trusted));
            output.push_str("</mark>");
            index = end;
            continue;
        }

        let Some(ch) = line[index..].chars().next() else {
            break;
        };
        output.push(ch);
        index += ch.len_utf8();
    }
    output
}

/// Finds a matching code-span delimiter run at or after a byte offset.
fn find_backtick_run(line: &str, mut index: usize, run_len: usize) -> Option<usize> {
    while index < line.len() {
        if line[index..].starts_with(&"`".repeat(run_len)) {
            return Some(index);
        }
        index += line[index..].chars().next()?.len_utf8();
    }
    None
}

/// Finds valid single-dollar math at a byte offset, excluding currency-like text.
fn locate_inline_dollar_math_source(line: &str, index: usize) -> Option<(usize, String)> {
    if !line[index..].starts_with('$')
        || line[index..].starts_with("$$")
        || is_escaped_ascii(line, index)
    {
        return None;
    }
    let mut cursor = index + 1;
    while cursor < line.len() {
        if line[cursor..].starts_with('$')
            && !line[cursor..].starts_with("$$")
            && !is_escaped_ascii(line, cursor)
        {
            let body = &line[index + 1..cursor];
            if valid_inline_math_body(body)
                && !looks_like_export_currency(line, index, cursor, body)
            {
                return Some((cursor + 1, body.to_string()));
            }
            return None;
        }
        cursor += line[cursor..].chars().next()?.len_utf8();
    }
    None
}

/// Finds a superscript or subscript span and its HTML tag at a byte offset.
fn locate_inline_script_source(line: &str, index: usize) -> Option<(usize, String, &'static str)> {
    if is_escaped_ascii(line, index) {
        return None;
    }

    if line[index..].starts_with('^') {
        locate_script_close(line, index, '^').map(|(end, body)| (end, body, "sup"))
    } else if is_single_tilde_marker(line, index) {
        locate_script_close(line, index, '~').map(|(end, body)| (end, body, "sub"))
    } else {
        None
    }
}

fn locate_inline_highlight_source(line: &str, index: usize) -> Option<(usize, &str)> {
    if !line[index..].starts_with("==")
        || is_escaped_ascii(line, index)
        || previous_char(line, index) == Some('=')
    {
        return None;
    }
    let body_start = index + 2;
    let first = line[body_start..].chars().next()?;
    if first == '=' {
        return None;
    }

    let mut cursor = body_start + first.len_utf8();
    while cursor < line.len() {
        if line[cursor..].starts_with("==")
            && !is_escaped_ascii(line, cursor)
            && previous_char(line, cursor).is_some_and(|ch| !ch.is_whitespace())
        {
            return Some((cursor + 2, &line[body_start..cursor]));
        }
        cursor += line[cursor..].chars().next()?.len_utf8();
    }

    None
}

/// Finds a matching script delimiter around ASCII alphanumeric content.
fn locate_script_close(line: &str, index: usize, marker: char) -> Option<(usize, String)> {
    let prev = previous_char(line, index)?;
    if !prev.is_ascii_alphanumeric() {
        return None;
    }

    let body_start = index + marker.len_utf8();
    let first = line[body_start..].chars().next()?;
    if !first.is_ascii_alphanumeric() {
        return None;
    }

    let mut cursor = body_start;
    while cursor < line.len() {
        if line[cursor..].starts_with(marker)
            && !is_escaped_ascii(line, cursor)
            && (marker != '~' || is_single_tilde_marker(line, cursor))
        {
            let body = &line[body_start..cursor];
            return body
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric())
                .then(|| (cursor + marker.len_utf8(), body.to_string()));
        }
        cursor += line[cursor..].chars().next()?.len_utf8();
    }

    None
}

/// Returns the character immediately before a UTF-8 byte offset.
fn previous_char(line: &str, index: usize) -> Option<char> {
    line.get(..index)?.chars().next_back()
}

/// Distinguishes one subscript tilde from strikethrough delimiters.
fn is_single_tilde_marker(line: &str, index: usize) -> bool {
    line[index..].starts_with('~')
        && previous_char(line, index).is_none_or(|ch| ch != '~')
        && line[index + 1..].chars().next().is_none_or(|ch| ch != '~')
}

/// Finds a nonempty `\(...\)` formula beginning at a byte offset.
fn locate_inline_paren_math_source(line: &str, index: usize) -> Option<(usize, String)> {
    if !line[index..].starts_with("\\(") {
        return None;
    }
    let mut cursor = index + 2;
    while cursor + 1 < line.len() {
        if line[cursor..].starts_with("\\)") {
            let body = &line[index + 2..cursor];
            if valid_inline_math_body(body) {
                return Some((cursor + 2, body.to_string()));
            }
            return None;
        }
        cursor += line[cursor..].chars().next()?.len_utf8();
    }
    None
}

/// Rejects empty, multiline, or whitespace-padded inline formulas.
fn valid_inline_math_body(body: &str) -> bool {
    !body.is_empty() && !body.contains(['\n', '\r']) && body.trim() == body && !body.is_empty()
}

/// Reports whether an ASCII marker has an odd run of preceding backslashes.
fn is_escaped_ascii(line: &str, index: usize) -> bool {
    let mut slash_count = 0usize;
    let mut cursor = index;
    while cursor > 0 && line.as_bytes()[cursor - 1] == b'\\' {
        slash_count += 1;
        cursor -= 1;
    }
    slash_count % 2 == 1
}

/// Screens dollar-delimited text that resembles a numeric currency amount.
fn looks_like_export_currency(line: &str, open: usize, close: usize, body: &str) -> bool {
    let prev_is_digit = open > 0 && line.as_bytes()[open - 1].is_ascii_digit();
    let next_is_digit = close + 1 < line.len() && line.as_bytes()[close + 1].is_ascii_digit();
    (prev_is_digit || next_is_digit)
        || (body
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, '.' | ',' | '_'))
            && body.chars().any(|ch| ch.is_ascii_digit())
            && body.len() > 1)
}

/// Sanitizes root HTML regions and embeds local sources in image elements.
fn rewrite_unsafe_html_blocks(
    markdown: &str,
    base_dir: Option<&Path>,
    root: Option<&Path>,
    trusted: &TrustedHtml,
) -> String {
    let lines = markdown.split('\n').collect::<Vec<_>>();
    let mut rewritten = Vec::with_capacity(lines.len());
    let mut index = 0usize;
    let mut active_fence: Option<(char, usize)> = None;

    while index < lines.len() {
        let line = lines[index];
        if let Some((marker, run_len)) = active_fence {
            rewritten.push(line.to_string());
            if is_closing_fence(line, marker, run_len) {
                active_fence = None;
            }
            index += 1;
            continue;
        }

        if let Some(fence) = opening_fence(line) {
            active_fence = Some(fence);
            rewritten.push(line.to_string());
            index += 1;
            continue;
        }

        let Some(html_start) = root_html_start(line) else {
            rewritten.push(line.to_string());
            index += 1;
            continue;
        };

        let end = collect_export_html_region(&lines, index, &html_start);
        let raw = lines[index..end].join("\n");
        if let Some(image) = parse_html_image_block(&raw) {
            let src = local_image_data_uri(&image.src, base_dir, root)
                .unwrap_or_else(|| image.src.clone());
            rewritten.push(trusted.hold(image.to_sanitized_html_with_src(&src)));
        } else {
            let sanitized = sanitize_html_for_export_with_image_src(&raw, &|src| {
                local_image_data_uri(src, base_dir, root).unwrap_or_else(|| src.to_string())
            });
            // One placeholder line: a blank line inside the HTML no longer
            // ends pulldown-cmark's raw HTML block halfway.
            rewritten.push(trusted.hold(sanitized));
        }
        index = end;
    }

    rewritten.join("\n")
}

/// Replaces root display-math blocks with SVG or escaped error text.
fn rewrite_display_math_blocks(markdown: &str, theme: &Theme, trusted: &TrustedHtml) -> String {
    let lines = markdown.split('\n').collect::<Vec<_>>();
    let mut rewritten = Vec::with_capacity(lines.len());
    let mut index = 0usize;
    let mut active_fence: Option<(char, usize)> = None;

    while index < lines.len() {
        let line = lines[index];
        if let Some((marker, run_len)) = active_fence {
            rewritten.push(line.to_string());
            if is_closing_fence(line, marker, run_len) {
                active_fence = None;
            }
            index += 1;
            continue;
        }

        if let Some(fence) = opening_fence(line) {
            active_fence = Some(fence);
            rewritten.push(line.to_string());
            index += 1;
            continue;
        }

        if !is_root_display_math_start(line) {
            rewritten.push(line.to_string());
            index += 1;
            continue;
        }

        let end = collect_display_math_region(&lines, index);
        let raw = lines[index..end].join("\n");
        if let Some(source) = parse_display_math_source(&raw) {
            match render_latex_to_svg(
                &source.body,
                theme.colors.text_default,
                theme.typography.text_size,
                crate::components::MathMode::Display,
            ) {
                Ok(svg) => {
                    rewritten.push(trusted.hold(format!("<div class=\"vlt-math\">{svg}</div>")))
                }
                Err(_) => rewritten.push(trusted.hold(format!(
                    "<pre class=\"vlt-math-error\">{}</pre>",
                    escape_html(&raw)
                ))),
            }
        } else {
            rewritten.push(raw);
        }
        index = end;
    }

    rewritten.join("\n")
}

/// Replaces Mermaid fences with embedded SVG images or escaped error text.
fn rewrite_mermaid_blocks(markdown: &str, theme: &Theme, trusted: &TrustedHtml) -> String {
    let palette = MermaidPalette::from_theme(theme);
    let lines = markdown.split('\n').collect::<Vec<_>>();
    let mut rewritten = Vec::with_capacity(lines.len());
    let mut index = 0usize;

    while index < lines.len() {
        let line = lines[index];
        let Some(fence) = parse_mermaid_fence_start(line) else {
            rewritten.push(line.to_string());
            index += 1;
            continue;
        };

        let mut end = index + 1;
        while end < lines.len() && !is_mermaid_closing_fence(lines[end], fence) {
            end += 1;
        }
        if end >= lines.len() {
            rewritten.push(line.to_string());
            index += 1;
            continue;
        }

        let raw = lines[index..=end].join("\n");
        if let Some(source) = parse_mermaid_fence_source(&raw) {
            match render_mermaid_to_svg(&source.body, &palette) {
                Ok(svg) => {
                    let src = data_uri_for_bytes("image/svg+xml", svg.as_bytes());
                    rewritten.push(trusted.hold(format!(
                        "<div class=\"vlt-mermaid\"><img alt=\"Mermaid diagram\" src=\"{src}\"></div>"
                    )));
                }
                Err(_) => rewritten.push(trusted.hold(format!(
                    "<pre class=\"vlt-mermaid-error\">{}</pre>",
                    escape_html(&raw)
                ))),
            }
        } else {
            rewritten.push(raw);
        }
        index = end + 1;
    }

    rewritten.join("\n")
}

/// Embeds a Markdown image destination when it resolves to a supported local file.
fn rewrite_local_image_event<'a>(
    event: Event<'a>,
    base_dir: Option<&Path>,
    root: Option<&Path>,
) -> Event<'a> {
    match event {
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => {
            let dest_url = local_image_data_uri(dest_url.as_ref(), base_dir, root)
                .map(CowStr::from)
                .unwrap_or(dest_url);
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            })
        }
        event => event,
    }
}

/// Reads a supported local image as a data URI, leaving remote sources alone.
/// Points `[[wiki]]` links at the Markdown file they name, matching how the
/// editor opens them.
fn rewrite_wiki_link_event(event: Event<'_>) -> Event<'_> {
    match event {
        Event::Start(Tag::Link {
            link_type: link_type @ LinkType::WikiLink { .. },
            dest_url,
            title,
            id,
        }) => {
            let dest_url = wiki_link_file_target(&dest_url)
                .map(|(file, anchor)| match anchor {
                    Some(anchor) => CowStr::from(format!("{file}#{anchor}")),
                    None => CowStr::from(file),
                })
                .unwrap_or(dest_url);
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            })
        }
        event => event,
    }
}

fn local_image_data_uri(
    source: &str,
    base_dir: Option<&Path>,
    root: Option<&Path>,
) -> Option<String> {
    let rooted = crate::components::markdown::image::apply_image_root(source, root);
    let source = rooted.as_str();
    if source.is_empty()
        || source.starts_with('#')
        || source.starts_with("data:")
        || net::is_remote_image_source(source)
    {
        return None;
    }

    if base_dir.is_none() && !Path::new(source).is_absolute() {
        return None;
    }
    let resolved = resolve_local_image_path(source, base_dir);
    let mime = image_mime_from_path(&resolved)?;
    // Only real image files, and not without limit: `pic.png` linking to
    // another file, or a huge file, stays a plain reference.
    let target = fs::canonicalize(&resolved).ok()?;
    image_mime_from_path(&target)?;
    if fs::metadata(&target).ok()?.len() > MAX_EMBEDDED_IMAGE_BYTES {
        return None;
    }
    let bytes = fs::read(&target).ok()?;
    Some(data_uri_for_bytes(mime, &bytes))
}

/// Largest local image embedded into an export (32 MiB).
const MAX_EMBEDDED_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

/// Maps supported image filename extensions to MIME types.
fn image_mime_from_path(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_string_lossy().to_ascii_lowercase();
    match extension.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

/// Base64-encodes bytes into an image data URI.
fn data_uri_for_bytes(mime: &str, bytes: &[u8]) -> String {
    format!(
        "data:{mime};base64,{}",
        general_purpose::STANDARD.encode(bytes)
    )
}

/// Parsed root HTML opening tag used to bound a sanitization region.
#[derive(Clone, Debug)]
struct ExportHtmlStart {
    /// Lowercase tag name used to locate its closing tag.
    name: String,
    /// Whether the element needs no separate closing tag.
    self_closing: bool,
    /// Whether its closing tag appears on the opening line.
    closes_same_line: bool,
}

/// Parses a root HTML start tag with up to three spaces of indentation.
fn root_html_start(line: &str) -> Option<ExportHtmlStart> {
    let trimmed = line.trim_start();
    if line.len() - trimmed.len() > 3 || trimmed.starts_with("<!--") {
        return None;
    }

    let tagged = trimmed.strip_prefix('<')?;
    if tagged.starts_with('/') || tagged.starts_with('!') || tagged.starts_with('?') {
        return None;
    }
    let name_len = tagged
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
        .map(char::len_utf8)
        .sum::<usize>();
    if name_len == 0 {
        return None;
    }
    let name = tagged[..name_len].to_ascii_lowercase();
    let suffix = &tagged[name_len..];
    let next = suffix.chars().next()?;
    if !matches!(next, '>' | ' ' | '\t' | '/') {
        return None;
    }
    Some(ExportHtmlStart {
        self_closing: trimmed.ends_with("/>") || is_export_void_html_tag(&name),
        closes_same_line: trimmed.to_ascii_lowercase().contains(&format!("</{name}>")),
        name,
    })
}

/// Recognizes standalone HTML tags handled by the export sanitizer.
fn is_export_void_html_tag(name: &str) -> bool {
    matches!(name, "br" | "hr" | "img")
}

/// Finds the exclusive end of a root HTML region before a blank line or close.
fn collect_export_html_region(lines: &[&str], start: usize, html: &ExportHtmlStart) -> usize {
    if html.self_closing || html.closes_same_line {
        return start + 1;
    }

    let close = format!("</{}>", html.name);
    let mut index = start + 1;
    let mut first_blank = None;
    while index < lines.len() {
        let line = lines[index];
        if line.to_ascii_lowercase().contains(&close) {
            return index + 1;
        }
        if line.trim().is_empty() {
            if html.name != "div" {
                return index;
            }
            first_blank.get_or_insert(index);
        }
        index += 1;
    }

    first_blank.unwrap_or(lines.len())
}

/// Parses a Markdown code fence marker and run length at block scope.
fn opening_fence(line: &str) -> Option<(char, usize)> {
    let trimmed = line.trim_start();
    if line.len() - trimmed.len() > 3 {
        return None;
    }

    let marker = trimmed.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }

    let run_len = trimmed.chars().take_while(|ch| *ch == marker).count();
    (run_len >= 3).then_some((marker, run_len))
}

/// Checks for a matching or longer closing Markdown code fence.
fn is_closing_fence(line: &str, marker: char, opening_run_len: usize) -> bool {
    let trimmed = line.trim_start();
    if line.len() - trimmed.len() > 3 {
        return false;
    }

    let run_len = trimmed.chars().take_while(|ch| *ch == marker).count();
    run_len >= opening_run_len && trimmed[marker.len_utf8() * run_len..].trim().is_empty()
}

/// Detects an HTML comment opener at block scope.
fn is_root_comment_start(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("<!--") && line.len() - trimmed.len() <= 3
}

/// Detects a display-math opener at block scope.
fn is_root_display_math_start(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("$$") && line.len() - trimmed.len() <= 3
}

/// Finds the exclusive end of a display-math region before a blank line.
fn collect_display_math_region(lines: &[&str], start: usize) -> usize {
    let opener = lines[start].trim_start().trim_end();
    if opener != "$$" && opener[2..].contains("$$") {
        return start + 1;
    }

    let mut index = start + 1;
    while index < lines.len() {
        if lines[index].trim() == "$$" {
            return index + 1;
        }
        if lines[index].trim().is_empty() {
            return index;
        }
        index += 1;
    }
    lines.len()
}

/// Generates standalone export CSS from theme colors, dimensions, and fonts.
fn theme_css(theme: &Theme, fonts: &FontSettings) -> String {
    let css = velin_theme_css(theme, fonts);
    match &theme.css {
        // A Typora theme: its own style sheet after Velin's base styles.
        // Neither the name nor the sheet may end the `<style>` element
        // (`</style><img onerror=…>`) or, for the name, the comment.
        Some(typora) => format!(
            "{css}\n/* Typora theme: {} */\n{}\n",
            theme.name.replace("*/", "* /").replace('<', "\\3c "),
            typora.replace("</", "<\\/")
        ),
        None => css,
    }
}

fn velin_theme_css(theme: &Theme, fonts: &FontSettings) -> String {
    let c = &theme.colors;
    let d = &theme.dimensions;
    let t = &theme.typography;
    let color_scheme = if c.editor_background.l >= 0.5 {
        "light"
    } else {
        "dark"
    };
    let pre_overflow = "overflow: auto;";
    let media_overflow = "overflow-x: auto;";
    let mut css = format!(
        r#":root {{
  color-scheme: {};
  --vlt-bg: {};
  --vlt-text: {};
  --vlt-muted: {};
  --vlt-link: {};
  --vlt-border: {};
  --vlt-code-bg: {};
  --vlt-code-text: {};
  --vlt-comment-bg: {};
  --vlt-highlight-bg: {};
  --vlt-table-head-bg: {};
  --vlt-table-cell-bg: {};
  --vlt-quote-border: {};
  --vlt-quote-text: {};
  --vlt-callout-note-bg: {};
  --vlt-callout-note-border: {};
  --vlt-callout-tip-bg: {};
  --vlt-callout-tip-border: {};
  --vlt-callout-important-bg: {};
  --vlt-callout-important-border: {};
  --vlt-callout-warning-bg: {};
  --vlt-callout-warning-border: {};
  --vlt-callout-caution-bg: {};
  --vlt-callout-caution-border: {};
}}

* {{ box-sizing: border-box; }}
html {{ background-color: var(--vlt-bg); color: var(--vlt-text); }}
body {{
  margin: 0;
  background-color: var(--vlt-bg);
  color: var(--vlt-text);
  font-family: {};
  font-size: {}px;
  line-height: {};
}}
{}
p, ul, ol, blockquote, pre, table, hr {{ margin: 0 0 1rem; }}
h1, h2, h3, h4, h5, h6 {{
  margin: 1.6em 0 0.65em;
  line-height: 1.2;
  font-weight: {};
}}
h1 {{ color: {}; font-size: {}px; border-bottom: 1px solid; border-color: {}; padding-bottom: 0.2em; }}
h2 {{ color: {}; font-size: {}px; border-bottom: 1px solid; border-color: {}; padding-bottom: 0.18em; }}
h3 {{ color: {}; font-size: {}px; }}
h4 {{ color: {}; font-size: {}px; }}
h5 {{ color: {}; font-size: {}px; }}
h6 {{ color: {}; font-size: {}px; }}
a {{ color: var(--vlt-link); text-decoration-thickness: 0.08em; text-underline-offset: 0.18em; }}
blockquote {{
  margin-left: 0;
  padding: 0.5rem 0 0.5rem 1rem;
  border-left: 3px solid;
  border-color: var(--vlt-quote-border);
  color: var(--vlt-quote-text);
}}
.markdown-alert {{
  margin: 0 0 1rem;
  padding: 0.75rem 1rem;
  border-left: 4px solid;
  border-radius: {}px;
  color: var(--vlt-quote-text);
}}
.markdown-alert > :last-child {{ margin-bottom: 0; }}
.markdown-alert-title {{
  margin: 0 0 0.5rem;
  font-weight: 600;
  color: var(--vlt-callout-accent);
}}
details.markdown-alert > summary {{ cursor: pointer; }}
details.markdown-alert:not([open]) > summary {{ margin-bottom: 0; }}
@media print {{
  details.markdown-alert::details-content {{ content-visibility: visible; display: block; }}
}}
.markdown-alert-note {{ --vlt-callout-accent: var(--vlt-callout-note-border); background-color: var(--vlt-callout-note-bg); border-color: var(--vlt-callout-note-border); }}
.markdown-alert-tip {{ --vlt-callout-accent: var(--vlt-callout-tip-border); background-color: var(--vlt-callout-tip-bg); border-color: var(--vlt-callout-tip-border); }}
.markdown-alert-important {{ --vlt-callout-accent: var(--vlt-callout-important-border); background-color: var(--vlt-callout-important-bg); border-color: var(--vlt-callout-important-border); }}
.markdown-alert-warning {{ --vlt-callout-accent: var(--vlt-callout-warning-border); background-color: var(--vlt-callout-warning-bg); border-color: var(--vlt-callout-warning-border); }}
.markdown-alert-caution {{ --vlt-callout-accent: var(--vlt-callout-caution-border); background-color: var(--vlt-callout-caution-bg); border-color: var(--vlt-callout-caution-border); }}
code {{
  background-color: var(--vlt-code-bg);
  color: var(--vlt-code-text);
  border-radius: 4px;
  padding: 0.12em 0.32em;
  font-family: {};
  font-size: {}px;
}}
pre {{
  {}
  background-color: var(--vlt-code-bg);
  color: var(--vlt-code-text);
  border-radius: {}px;
  padding: 1rem;
}}
pre code {{ padding: 0; background-color: transparent; }}
.vlt-comment {{
  white-space: pre-wrap;
  background-color: var(--vlt-comment-bg);
  color: var(--vlt-text);
}}
.vlt-raw-html {{
  white-space: pre-wrap;
  background-color: var(--vlt-code-bg);
  color: var(--vlt-code-text);
}}
.vlt-math {{
  display: flex;
  justify-content: center;
  margin: 1rem 0;
  {}
}}
.vlt-math svg {{
  max-width: 100%;
  height: auto;
}}
.vlt-mermaid {{
  display: flex;
  justify-content: center;
  margin: 1rem 0;
  {}
}}
.vlt-mermaid img {{
  max-width: 100%;
  height: auto;
  display: block;
  margin: 0 auto;
}}
.vlt-inline-math {{
  display: inline-flex;
  align-items: center;
  vertical-align: middle;
  max-width: 100%;
}}
.vlt-inline-math svg {{
  /* At its own size, as in the editor: tall formulas (sums, fractions)
     squeezed to one line were unreadably small. Only a formula wider
     than the column shrinks. */
  max-width: 100%;
  height: auto;
}}
.vlt-math-error {{
  white-space: pre-wrap;
  background-color: var(--vlt-code-bg);
  color: var(--vlt-code-text);
}}
.vlt-mermaid-error {{
  white-space: pre-wrap;
  background-color: var(--vlt-code-bg);
  color: var(--vlt-code-text);
}}
table {{
  width: 100%;
  border-collapse: collapse;
  display: table;
}}
th, td {{
  border: 1px solid;
  border-color: var(--vlt-border);
  padding: 0.5rem 0.65rem;
  vertical-align: top;
}}
th {{ background-color: var(--vlt-table-head-bg); font-weight: 600; }}
td {{ background-color: var(--vlt-table-cell-bg); }}
mark {{ background-color: var(--vlt-highlight-bg); color: inherit; border-radius: 2px; }}
img {{ max-width: 100%; height: auto; display: block; margin: 1rem auto; }}
hr {{ border: 0; border-top: 1px solid; border-color: var(--vlt-border); }}
.footnote-definition {{
  color: var(--vlt-muted);
  font-size: 0.92em;
}}
"#,
        color_scheme,
        css_color(c.editor_background),
        css_color(c.text_default),
        css_color(c.dialog_muted),
        css_color(c.text_link),
        css_color(c.table_border),
        css_color(c.code_bg),
        css_color(c.code_text),
        css_color(c.comment_bg),
        css_color(c.highlight_bg),
        css_color(c.table_header_bg),
        css_color(c.table_cell_bg),
        css_color(c.border_quote),
        css_color(c.text_quote),
        css_color(c.callout_note_bg),
        css_color(c.callout_note_border),
        css_color(c.callout_tip_bg),
        css_color(c.callout_tip_border),
        css_color(c.callout_important_bg),
        css_color(c.callout_important_border),
        css_color(c.callout_warning_bg),
        css_color(c.callout_warning_border),
        css_color(c.callout_caution_bg),
        css_color(c.callout_caution_border),
        fonts.body.css_font_family(),
        t.text_size,
        t.text_line_height,
        document_layout_css(),
        css_font_weight(&t.h1_weight),
        css_color(c.text_h1),
        t.h1_size,
        css_color(c.border_h1),
        css_color(c.text_h2),
        t.h2_size,
        css_color(c.border_h2),
        css_color(c.text_h3),
        t.h3_size,
        css_color(c.text_h4),
        t.h4_size,
        css_color(c.text_h5),
        t.h5_size,
        css_color(c.text_h6),
        t.h6_size,
        d.callout_radius,
        fonts.code.css_font_family(),
        t.code_size,
        pre_overflow,
        d.code_bg_radius,
        media_overflow,
        media_overflow
    );
    css.push_str(&syntax_highlight_css(theme));
    css
}

/// Replaces screen layout CSS with A4 print rules for Chromium output.
fn chromium_pdf_theme_css(
    theme: &Theme,
    fonts: &FontSettings,
    options: &PdfExportOptions,
) -> String {
    let mut css = theme_css(theme, fonts);
    css = css.replace(
        document_layout_css(),
        ".vlt-document {\n  width: auto;\n  max-width: none;\n  margin: 0;\n  padding: 0;\n}",
    );
    css.push_str("\n\n");
    css.push_str(&options.page_css());
    css.push_str(
        r#"

@media print {
  html,
  body {
    background-color: var(--vlt-bg);
    border: 0;
    outline: 0;
    box-shadow: none;
    print-color-adjust: exact;
    -webkit-print-color-adjust: exact;
  }

  .vlt-document {
    width: auto;
    max-width: none;
    margin: 0;
    padding: 0;
    border: 0;
    outline: 0;
    box-shadow: none;
  }

  pre,
  code {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  img,
  svg {
    max-width: 100%;
    height: auto;
    break-inside: avoid;
  }

  table,
  blockquote,
  .markdown-alert,
  pre,
  .vlt-math,
  .vlt-mermaid {
    break-inside: avoid;
  }
}
"#,
    );
    css
}

/// Resolves the fallback font stacks used by basic HTML export.
fn default_font_settings() -> FontSettings {
    FontSettings::resolve(
        FontPreferences::default(),
        &FontCatalog::from_names(vec![".SystemUIFont".into()]),
        std::env::consts::OS,
    )
    .expect("default export font stacks are valid")
}

/// Returns the standalone document container rule replaced for PDF export.
fn document_layout_css() -> &'static str {
    ".vlt-document {\n  width: min(100% - 48px, 920px);\n  margin: 0 auto;\n  padding: 48px 0 72px;\n}"
}

/// Detects Tibetan code points for the exported document language.
fn contains_tibetan_text(text: &str) -> bool {
    text.chars()
        .any(|ch| ('\u{0f00}'..='\u{0fff}').contains(&ch))
}

/// Converts GPUI color values to CSS `rgba(...)` text.
pub(super) fn css_color(color: Hsla) -> String {
    let color = Rgba::from(color);
    format!(
        "rgba({},{},{},{:.3})",
        css_color_channel(color.r),
        css_color_channel(color.g),
        css_color_channel(color.b),
        color.a.clamp(0.0, 1.0)
    )
}

/// Clamps and rounds a normalized color channel to an 8-bit component.
fn css_color_channel(channel: f32) -> u8 {
    (channel.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Converts the theme's font-weight enum to a CSS numeric weight.
fn css_font_weight(weight: &FontWeightDef) -> u16 {
    match weight {
        FontWeightDef::Thin => 100,
        FontWeightDef::Light => 300,
        FontWeightDef::Normal => 400,
        FontWeightDef::Medium => 500,
        FontWeightDef::Semibold => 600,
        FontWeightDef::Bold => 700,
        FontWeightDef::Extrabold => 800,
        FontWeightDef::Black => 900,
    }
}

/// Escapes text for HTML content and attribute use.
pub(super) fn escape_html(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::{
        contains_tibetan_text, render_chromium_pdf_html_with_base_dir_and_fonts, render_html,
        render_html_with_base_dir, render_html_without_styles,
    };
    use crate::fonts::{FontCatalog, FontPreferences, FontSettings, SYSTEM_UI_FONT};
    use crate::theme::Theme;
    use std::fs;
    use uuid::Uuid;

    #[test]
    fn html_without_styles_has_no_css() {
        let html = render_html_without_styles(
            "# Title

**bold**",
            &Theme::default_theme(),
            "Doc",
            None,
        );
        assert!(!html.contains("<style"), "{html}");
        assert!(html.contains("<strong>bold</strong>"), "{html}");
        assert!(html.contains("<title>Doc</title>"), "{html}");
    }

    #[test]
    fn renders_complete_html_document_with_theme_css() {
        let html = render_html("# Title\n\ntext", &Theme::default_theme(), "Doc");

        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("<html lang=\"en\">"));
        assert!(html.contains("<title>Doc</title>"));
        assert!(html.contains("<style>"));
        assert!(html.contains("--vlt-bg:"));
        assert!(html.contains("<main class=\"vlt-document\" id=\"write\">"));
        assert!(html.contains("<h1 id=\"title\">Title</h1>"));
        assert!(html.contains("<p>text</p>"));
    }

    #[test]
    fn exports_distinct_safely_serialized_body_and_code_font_stacks() {
        let fonts = FontSettings::resolve(
            FontPreferences {
                body_stack: "'Body Family', sans-serif".into(),
                code_stack: "'Code \\\"Family', monospace".into(),
                ui_stack: ".SystemUIFont".into(),
            },
            &FontCatalog::from_names(Vec::new()),
            "windows",
        )
        .unwrap();
        let html = super::render_html_with_base_dir_and_fonts(
            "text `code`",
            &Theme::default_theme(),
            "Doc",
            None,
            &fonts,
        );
        assert!(html.contains("font-family: \"Body Family\", sans-serif"));
        assert!(html.contains("font-family: \"Code \\\"Family\", monospace"));
        assert!(!html.contains("Code \"Family"));
    }
    #[test]
    fn detects_tibetan_text_for_document_language() {
        assert!(contains_tibetan_text("\u{0f56}\u{0f7c}\u{0f51}"));
        assert!(!contains_tibetan_text("Chinese text"));
    }

    #[test]
    fn exports_tibetan_with_language_and_font_fallbacks() {
        let markdown = concat!(
            "\u{0f56}\u{0f7c}\u{0f51}\u{0f0b}\u{0f61}\u{0f72}\u{0f42}",
            " ",
            "\u{0f56}\u{0f7c}\u{0f51}\u{0f0b}\u{0f61}\u{0f72}\u{0f42} "
        );
        let html = render_html(markdown, &Theme::default_theme(), "Doc");

        assert!(html.contains("<html lang=\"bo\">"));
        assert!(html.contains("\u{0f56}\u{0f7c}\u{0f51}"));
        assert!(html.contains("\u{0f61}\u{0f72}\u{0f42}"));
        assert!(html.contains("\"Noto Serif Tibetan\""));
        assert!(html.contains("\"Microsoft Himalaya\""));
    }
    #[test]
    fn emits_pdf_compatible_theme_css() {
        let html = render_html("# Title\n\ntext", &Theme::default_theme(), "Doc");

        assert!(!html.contains("hsla("));
        assert!(html.contains("color-scheme: dark;"));
        assert!(html.contains("--vlt-bg: rgba(25,25,25,1.000);"));
        assert!(html.contains("html { background-color: var(--vlt-bg); color: var(--vlt-text); }"));
        assert!(html.contains("background-color: var(--vlt-code-bg);"));
        assert!(html.contains("border: 1px solid;\n  border-color: var(--vlt-border);"));
        assert!(html.contains(
            ".markdown-alert-note { --vlt-callout-accent: var(--vlt-callout-note-border); background-color: var(--vlt-callout-note-bg); border-color: var(--vlt-callout-note-border); }"
        ));
        assert!(!html.contains("background: var("));
        assert!(!html.contains("border-left-color:"));
    }

    #[test]
    fn light_theme_exports_light_color_scheme() {
        let html = render_html("# Title\n\ntext", &Theme::light_theme(), "Doc");

        assert!(html.contains("color-scheme: light;"));
        assert!(html.contains("--vlt-bg: rgba(247,248,251,1.000);"));
        assert!(!html.contains("color-scheme: dark;"));
    }

    #[test]
    fn chromium_pdf_light_theme_clears_print_container_frames() {
        let fonts = FontSettings::resolve(
            FontPreferences::default(),
            &FontCatalog::from_names(vec![SYSTEM_UI_FONT.into()]),
            std::env::consts::OS,
        )
        .expect("default font stacks are valid");
        let html = render_chromium_pdf_html_with_base_dir_and_fonts(
            "# Title\n\ntext",
            &Theme::light_theme(),
            "Doc",
            None,
            &fonts,
            &crate::export::PdfExportOptions::default(),
        );

        assert!(html.contains("color-scheme: light;"));
        assert!(html.contains("background-color: var(--vlt-bg);"));
        assert!(html.contains("border: 0;"));
        assert!(html.contains("outline: 0;"));
        assert!(html.contains("box-shadow: none;"));
        assert!(!html.contains("color-scheme: dark;"));
    }

    #[test]
    fn enables_extended_markdown_features() {
        let markdown = "> [!NOTE]\n> body\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\n- [x] done\n\n~~old~~\n\nhello[^a]\n\n[^a]: footnote";
        let html = render_html(markdown, &Theme::default_theme(), "Doc");

        assert!(html.contains("markdown-alert-note"));
        assert!(html.contains("<table>"));
        assert!(html.contains("checked"));
        assert!(html.contains("<del>old</del>"));
        assert!(html.contains("footnote"));
    }

    #[test]
    fn sanitizes_document_html_wherever_the_parser_finds_it() {
        let markdown = concat!(
            "Text <img src=x onerror=alert(1)> und <a href=\"jav&#x61;script:alert(1)\">a</a>.\n\n",
            "[Link](javascript:alert(1)) [Daten](data:text/html,<b>x</b>) [Ent](jav&#x61;script:x)\n\n",
            "![Bild](javascript:alert(1))\n\n",
            "- <div onclick=\"alert(1)\">Liste</div>\n\n",
            "> <iframe srcdoc=\"<script>alert(1)</script>\"></iframe>\n\n",
            "Erlaubt: <span style=\"color:red\">rot</span> <kbd>K</kbd> <!-- weg -->\n\n",
            "[Gut](https://example.com)\n",
        );
        let html = render_html(markdown, &Theme::default_theme(), "Doc");
        let body = &html[html.find("<body>").unwrap()..];

        for forbidden in [
            "onerror",
            "onclick",
            "javascript:",
            "data:text/html",
            "<iframe",
            "srcdoc",
        ] {
            let live = body.match_indices(forbidden).any(|(index, _)| {
                !body[..index].ends_with("&lt;")
                    && body[..index].rfind('<') > body[..index].rfind('>')
            });
            assert!(!live, "{forbidden} in a live tag:\n{body}");
        }
        assert!(
            body.contains("&lt;img src=x onerror=alert(1)&gt;"),
            "{body}"
        );
        assert!(body.contains("<a href=\"\">Link</a>"), "{body}");
        assert!(body.contains("<a href=\"\">Daten</a>"), "{body}");
        assert!(body.contains("<span style=\"color:"), "{body}");
        assert!(body.contains("<kbd>K</kbd>"), "{body}");
        assert!(!body.contains("weg"), "{body}");
        assert!(
            body.contains("<a href=\"https://example.com\">Gut</a>"),
            "{body}"
        );
    }

    #[test]
    fn generated_html_still_passes_and_cannot_be_forged() {
        // A guessed placeholder, as a block and inline, puts nothing back.
        let markdown = "Formel $x^2$ im Text.\n\n$$\ny\n$$\n\n<!--vlt-trusted:00000000000000000000000000000000:0-->\n\nA <!--vlt-trusted:00000000000000000000000000000000:1--> B\n";
        let html = render_html(markdown, &Theme::default_theme(), "Doc");
        assert_eq!(
            html.matches("<span class=\"vlt-inline-math\"><svg").count(),
            1,
            "{html}"
        );
        assert_eq!(
            html.matches("<div class=\"vlt-math\"><svg").count(),
            1,
            "{html}"
        );
        assert!(!html.contains("<!--vlt-trusted"), "{html}");
        assert!(html.contains("<p>A  B</p>"), "{html}");
    }

    #[test]
    fn typora_css_cannot_end_the_style_element() {
        let mut theme = Theme::default_theme();
        theme.name = "Böse */ </style><script>x()</script>".into();
        theme.css = Some("p { color: red; } </style><img src=x onerror=alert(1)>".into());
        let html = render_html("x", &theme, "Doc");
        assert_eq!(html.matches("</style>").count(), 1, "{html}");
    }

    #[test]
    fn exports_obsidian_callouts_with_types_titles_and_folds() {
        let markdown = "> [!tip]- Eingeklappt\n> Versteckt.\n\n> [!faq] Warum *so*?\n> Weil.\n\n> [!rezept]\n> Mehl.\n\n> [!NOTE]\n> GitHub.\n\n> [!info]+\n> Offen.\n";
        let html = render_html(markdown, &Theme::default_theme(), "Doc");

        assert!(html.contains("<details class=\"markdown-alert markdown-alert-tip\" data-callout=\"tip\">\n<summary class=\"markdown-alert-title\">Eingeklappt</summary>"), "{html}");
        assert!(html.contains("<p>Versteckt.</p>\n</details>"), "{html}");
        // `faq` is a question, coloured like a warning; the title keeps its markup.
        assert!(html.contains("<blockquote class=\"markdown-alert markdown-alert-warning\" data-callout=\"faq\">\n<p class=\"markdown-alert-title\">Warum <em>so</em>?</p>"), "{html}");
        assert!(html.contains("<p>Weil.</p>"));
        // Unknown types are notes labelled with their name.
        assert!(
            html.contains("data-callout=\"rezept\">\n<p class=\"markdown-alert-title\">Rezept</p>"),
            "{html}"
        );
        assert!(
            html.contains("data-callout=\"note\">\n<p class=\"markdown-alert-title\">Note</p>"),
            "{html}"
        );
        assert!(html.contains("data-callout=\"info\" open>"), "{html}");
        // No raw marker survives.
        assert!(!html.contains("[!"), "{html}");
    }

    #[test]
    fn exported_callouts_keep_nesting_and_plain_quotes() {
        let markdown = "> [!note] Außen\n> Text\n>\n> > [!warning] Innen\n> > Vorsicht\n>\n> Nachher\n\n> \\[!note] kein Callout\n\n> [!note](https://example.com)\n\n> Zitat\n";
        let html = render_html(markdown, &Theme::default_theme(), "Doc");
        let outer = html.find("data-callout=\"note\"").expect("outer");
        let inner = html.find("data-callout=\"warning\"").expect("inner");
        let after = html.find("<p>Nachher</p>").expect("after");
        assert!(outer < inner && inner < after);
        assert_eq!(
            html.matches("<blockquote class=\"markdown-alert").count(),
            2,
            "{html}"
        );
        // Escaped headers, links and plain quotes stay block quotes.
        assert!(
            html.contains("<blockquote>\n<p>[!note] kein Callout</p>"),
            "{html}"
        );
        assert!(html.contains("<a href=\"https://example.com\">"), "{html}");
        assert!(html.contains("<blockquote>\n<p>Zitat</p>"), "{html}");
    }

    #[test]
    fn pdf_export_prints_folded_callouts_open() {
        let html = super::render_chromium_pdf_html_with_base_dir_and_fonts(
            "> [!tip]- Zu\n> Inhalt\n",
            &Theme::default_theme(),
            "Doc",
            None,
            &super::default_font_settings(),
            &crate::export::PdfExportOptions::default(),
        );
        assert!(html.contains("data-callout=\"tip\" open>"), "{html}");
    }

    #[test]
    fn renders_velin_comment_blocks_as_visible_escaped_text() {
        let markdown = "<!--\n<strong>not html</strong>\n-->";
        let html = render_html(markdown, &Theme::default_theme(), "Doc");

        assert!(html.contains("class=\"vlt-comment\""));
        assert!(html.contains("&lt;!--"));
        assert!(html.contains("&lt;strong&gt;not html&lt;/strong&gt;"));
        assert!(!html.contains("<!--\n<strong>not html</strong>\n-->"));
    }

    #[test]
    fn does_not_rewrite_comment_markers_inside_fenced_code() {
        let markdown = "```\n<!--\nnot a comment block\n-->\n```";
        let html = render_html(markdown, &Theme::default_theme(), "Doc");

        assert!(!html.contains("class=\"vlt-comment\""));
        assert!(html.contains("&lt;!--"));
        assert!(html.contains("not a comment block"));
    }

    #[test]
    fn escapes_risky_raw_html_blocks_for_export() {
        let html = render_html("<script>alert(1)</script>", &Theme::default_theme(), "Doc");
        // Whatever the sanitizer misses does not run: the page allows no script.
        assert!(html.contains(&format!(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"{}\">",
            super::EXPORT_CONTENT_SECURITY_POLICY
        )));

        assert!(html.contains("class=\"vlt-raw-html\""));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<script>alert(1)</script>"));
    }

    #[test]
    fn escapes_risky_child_inside_safe_html_for_export() {
        let html = render_html(
            "<div>safe<script>alert(1)</script>tail</div>",
            &Theme::default_theme(),
            "Doc",
        );

        assert!(html.contains("<div>safe"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("tail</div>"));
        assert!(!html.contains("<script>alert(1)</script>"));
    }

    #[test]
    fn sanitizes_safe_html_style_attributes_for_export() {
        let html = render_html(
            "<span style=\"color:blue; background-image:url(javascript:bad); background-color:#ff0; font-size:120%\">x</span>",
            &Theme::default_theme(),
            "Doc",
        );

        assert!(html.contains(
            "style=\"color: rgba(0,0,255,1.000); background-color: rgba(255,255,0,1.000); font-size: 120%;\""
        ));
        assert!(!html.contains("background-image"));
    }

    #[test]
    fn escapes_title_and_markdown_body_html() {
        let html = render_html("# A & B", &Theme::default_theme(), "A & <B>");

        assert!(html.contains("<title>A &amp; &lt;B&gt;</title>"));
        assert!(html.contains("<h1 id=\"a--b\">A &amp; B</h1>"));
    }

    #[test]
    fn exports_display_math_as_svg() {
        let html = render_html("$$\n\\frac{1}{2}\n$$", &Theme::default_theme(), "Doc");

        assert!(html.contains("class=\"vlt-math\""));
        assert!(html.contains("<svg"));
        assert!(!html.contains("$$\n\\frac{1}{2}\n$$"));
    }

    #[test]
    fn exports_mermaid_block_as_svg() {
        let html = render_html(
            "```mermaid\nflowchart LR\nA --> B\n```",
            &Theme::default_theme(),
            "Doc",
        );

        assert!(html.contains("class=\"vlt-mermaid\""));
        assert!(html.contains("<img alt=\"Mermaid diagram\""));
        assert!(html.contains("data:image/svg+xml;base64,"));
        assert!(!html.contains("```mermaid\nflowchart LR\nA --&gt; B\n```"));
    }

    #[test]
    fn exports_local_image_as_data_uri_when_base_dir_is_available() {
        let root = std::env::temp_dir().join(format!("velin-html-export-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).expect("create temp export dir");
        fs::write(
            root.join("diagram.svg"),
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"></svg>",
        )
        .expect("write local image");

        let html = render_html_with_base_dir(
            "![diagram](diagram.svg)",
            &Theme::default_theme(),
            "Doc",
            Some(&root),
        );
        let _ = fs::remove_dir_all(&root);

        assert!(html.contains("data:image/svg+xml;base64,"));
        assert!(!html.contains("src=\"diagram.svg\""));
    }

    #[test]
    fn exports_standalone_html_image_with_sanitized_zoom() {
        let root = std::env::temp_dir().join(format!("velin-html-export-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).expect("create temp export dir");
        fs::write(root.join("diagram.png"), [137, 80, 78, 71]).expect("write local image");

        let html = render_html_with_base_dir(
            "<img src=\"diagram.png\" alt=\"diagram\" style=\"color:red; zoom:80%; width:10px\" />",
            &Theme::default_theme(),
            "Doc",
            Some(&root),
        );
        let _ = fs::remove_dir_all(&root);

        assert!(html.contains("<img src=\"data:image/png;base64,"));
        assert!(html.contains("alt=\"diagram\""));
        assert!(html.contains("style=\"zoom: 80%;\""));
        assert!(!html.contains("color:red"));
        assert!(!html.contains("width:10px"));
    }

    #[test]
    fn exports_html_image_width_height_and_percent_encoded_source() {
        let root = std::env::temp_dir().join(format!("velin-html-export-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).expect("create temp export dir");
        fs::write(root.join("my diagram.png"), [137, 80, 78, 71]).expect("write local image");

        let html = render_html_with_base_dir(
            "<img src=\"my%20diagram.png\" width=\"320\" height=\"50%\" />\n\n![b](my%20diagram.png)",
            &Theme::default_theme(),
            "Doc",
            Some(&root),
        );
        let _ = fs::remove_dir_all(&root);

        assert!(html.contains("width=\"320\" height=\"50%\""));
        assert!(!html.contains("my%20diagram.png"));
        assert_eq!(html.matches("data:image/png;base64,").count(), 2);
    }

    #[test]
    fn exports_markdown_image_inside_centered_html_div_with_local_source() {
        let root = std::env::temp_dir().join(format!("velin-html-export-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).expect("create temp export dir");
        fs::write(root.join("banner.png"), [137, 80, 78, 71]).expect("write local image");

        let html = render_html_with_base_dir(
            "<div align=\"center\">\n\n![banner](banner.png)\n\n**Bold text**\n\n[Editor Showcase](./showcase.md)\n\n[![badge](https://example.com/badge.svg)](https://example.com)\n\n</div>",
            &Theme::default_theme(),
            "Doc",
            Some(&root),
        );
        let _ = fs::remove_dir_all(&root);

        assert!(html.contains("<div align=\"center\">"));
        assert!(html.contains("<img src=\"data:image/png;base64,"));
        assert!(html.contains("<strong>Bold text</strong>"));
        assert!(html.contains("<a href=\"./showcase.md\">Editor Showcase</a>"));
        assert!(html.contains("<a href=\"https://example.com\">"));
        assert!(html.contains("<img src=\"https://example.com/badge.svg\" alt=\"badge\">"));
        assert!(!html.contains("![banner](banner.png)"));
        assert!(!html.contains("class=\"vlt-raw-html\""));
    }

    #[test]
    fn export_keeps_missing_local_image_path() {
        let root = std::env::temp_dir().join(format!("velin-html-export-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).expect("create temp export dir");

        let html = render_html_with_base_dir(
            "![diagram](missing.png)",
            &Theme::default_theme(),
            "Doc",
            Some(&root),
        );
        let _ = fs::remove_dir_all(&root);

        assert!(html.contains("src=\"missing.png\""));
        assert!(!html.contains("data:image/png;base64,"));
    }

    #[test]
    fn exports_inline_math_as_svg() {
        let html = render_html("before $x^2$ after", &Theme::default_theme(), "Doc");

        assert!(html.contains("class=\"vlt-inline-math\""));
        assert!(html.contains("<svg"));
        assert!(!html.contains("$x^2$"));
        assert!(html.contains("before"));
        assert!(html.contains("after"));
    }

    #[test]
    fn export_inline_math_ignores_code_and_escaped_delimiters() {
        let html = render_html("`$x$` and \\$y$", &Theme::default_theme(), "Doc");

        assert!(!html.contains("class=\"vlt-inline-math\""));
        assert!(html.contains("$x$"));
        assert!(html.contains("$y$"));
    }

    #[test]
    fn exports_superscript_and_subscript_as_html_tags() {
        let html = render_html("x^2^ and H~2~O", &Theme::default_theme(), "Doc");

        assert!(html.contains("x<sup>2</sup>"));
        assert!(html.contains("H<sub>2</sub>O"));
    }

    #[test]
    fn exports_table_of_contents_as_nested_links() {
        let html = render_html(
            "[TOC]\n\n# Intro\n\n## Setup *fast*\n\n### Deep\n\n## Setup fast\n\n# Intro",
            &Theme::default_theme(),
            "Doc",
        );

        assert!(!html.contains("[TOC]"));
        assert!(html.contains("<h1 id=\"intro\">Intro</h1>"));
        assert!(html.contains("<h2 id=\"setup-fast\">"));
        assert!(html.contains("<h2 id=\"setup-fast-1\">"));
        assert!(html.contains("<h1 id=\"intro-1\">"));
        assert!(html.contains(
            "<nav class=\"vlt-toc\">\n<ul>\n<li><a href=\"#intro\">Intro</a>\n<ul>\n<li><a href=\"#setup-fast\">Setup fast</a>\n<ul>\n<li><a href=\"#deep\">Deep</a></li>\n</ul>\n</li>\n<li><a href=\"#setup-fast-1\">Setup fast</a></li>\n</ul>\n</li>\n<li><a href=\"#intro-1\">Intro</a></li>\n</ul>\n</nav>"
        ));
    }

    #[test]
    fn export_without_toc_still_anchors_headings() {
        let html = render_html(
            "# Intro\n\nText [toc] inline, see [setup](#setup-guide).\n\n## Setup `guide`",
            &Theme::default_theme(),
            "Doc",
        );

        assert!(html.contains("<h1 id=\"intro\">Intro</h1>"));
        assert!(html.contains("<h2 id=\"setup-guide\">"));
        assert!(html.contains("<a href=\"#setup-guide\">setup</a>"));
        assert!(html.contains("Text [toc] inline"));
        assert!(!html.contains("vlt-toc"));
    }

    #[test]
    fn heading_slugs_are_github_style_and_unique() {
        let html = render_html(
            "# Hello, World!\n\n# Hello World\n\n# Intro\n\n# Intro\n\n# Intro 1\n\n# Ünïcode Straße\n\n# ???",
            &Theme::default_theme(),
            "Doc",
        );

        assert!(html.contains("<h1 id=\"hello-world\">"));
        assert!(html.contains("<h1 id=\"hello-world-1\">"));
        assert!(html.contains("<h1 id=\"intro\">"));
        assert!(html.contains("<h1 id=\"intro-1\">Intro</h1>"));
        assert!(html.contains("<h1 id=\"intro-1-1\">Intro 1</h1>"));
        assert!(html.contains("<h1 id=\"ünïcode-straße\">"));
        assert!(html.contains("<h1 id=\"section\">"));
    }

    #[cfg(all(feature = "code-highlight-core", feature = "code-highlight-official"))]
    #[test]
    fn exports_fenced_code_with_syntax_highlighting() {
        let theme = Theme::default_theme();
        let html = render_html(
            "```rust\nfn main() { let s = \"<b>\"; }\n```",
            &theme,
            "Doc",
        );

        assert!(html.contains("<pre><code class=\"language-rust\">"));
        assert!(html.contains("<span class=\"vlt-syn-keyword\">fn</span>"));
        assert!(html.contains("<span class=\"vlt-syn-string\">&quot;&lt;b&gt;&quot;</span>"));
        assert!(!html.contains("<b>"));
        let keyword = super::css_color(theme.colors.code_syntax_keyword);
        assert!(html.contains(&format!(".vlt-syn-keyword {{ color: {keyword}; }}")));
    }

    #[test]
    fn unknown_or_plain_code_languages_stay_plain() {
        let html = render_html(
            "```klingon\nqapla' <x>\n```\n\n```text\nfn main() {}\n```\n\n```\nfn main() {}\n```",
            &Theme::default_theme(),
            "Doc",
        );

        assert!(
            html.contains(
                "<pre><code class=\"language-klingon\">qapla&#39; &lt;x&gt;\n</code></pre>"
            ) || html
                .contains("<pre><code class=\"language-klingon\">qapla' &lt;x&gt;\n</code></pre>")
        );
        assert!(html.contains("<pre><code class=\"language-text\">fn main() {}\n</code></pre>"));
        assert!(html.contains("<pre><code>fn main() {}\n</code></pre>"));
        assert!(!html.contains("<span class=\"vlt-syn-"));
    }

    #[test]
    fn highlighted_code_html_escapes_gaps_and_tokens() {
        let Some(html) = super::highlighted_code_block_html("js", "a < b && c > \"d\";\n") else {
            // Builds without grammars fall back to pulldown-cmark's output.
            return;
        };

        assert!(html.starts_with("<pre><code class=\"language-js\">"));
        assert!(html.ends_with("</code></pre>\n"));
        assert!(!html.contains(" < "));
        assert!(html.contains("&lt;"));
        assert!(html.contains("&amp;&amp;"));
    }

    #[test]
    fn exports_wiki_links_to_markdown_files() {
        let html = render_html(
            "See [[Other Note]] and [[dir/Spec.md#Setup|the spec]].",
            &Theme::default_theme(),
            "Doc",
        );

        assert!(html.contains("<a href=\"Other%20Note.md\">Other Note</a>"));
        assert!(html.contains("<a href=\"dir/Spec.md#Setup\">the spec</a>"));
    }

    #[test]
    fn export_omits_front_matter() {
        let html = render_html(
            "---\ntitle: Secret\n---\n# Body",
            &Theme::default_theme(),
            "Doc",
        );

        assert!(!html.contains("Secret"));
        assert!(!html.contains("<hr"));
        assert!(html.contains("<h1 id=\"body\">Body</h1>"));
    }

    #[test]
    fn exports_highlight_as_mark_tags() {
        let html = render_html(
            "a ==marked **bold**== b `==code==` and x == y\n\nTitle\n===",
            &Theme::default_theme(),
            "Doc",
        );

        assert!(html.contains("<mark>marked <strong>bold</strong></mark>"));
        assert!(html.contains("<code>==code==</code>"));
        assert!(html.contains("x == y"));
        assert!(html.contains("<h1 id=\"title\">Title</h1>"));
        assert!(html.contains("mark { background-color: var(--vlt-highlight-bg);"));
    }

    #[test]
    fn export_script_rewrite_ignores_code_escaped_and_strikethrough() {
        let html = render_html(
            "`x^2^ H~2~O` \\^2^ \\~2~ ~~old~~",
            &Theme::default_theme(),
            "Doc",
        );

        assert!(!html.contains("<sup>2</sup>"));
        assert!(!html.contains("<sub>2</sub>"));
        assert!(html.contains("<code>x^2^ H~2~O</code>"));
        assert!(html.contains("^2^"));
        assert!(html.contains("~2~"));
        assert!(html.contains("<del>old</del>"));
    }

    #[test]
    fn invalid_display_math_exports_escaped_raw_markdown() {
        let html = render_html("$$\n\\frac{a}\n$$", &Theme::default_theme(), "Doc");

        assert!(html.contains("class=\"vlt-math-error\""));
        assert!(html.contains("$$\n\\frac{a}\n$$"));
        assert!(!html.contains("class=\"vlt-math\"><svg"));
    }

    #[test]
    fn invalid_mermaid_exports_escaped_raw_markdown() {
        let html = render_html(
            "```mermaid\nnot a real mermaid diagram ::::\n```",
            &Theme::default_theme(),
            "Doc",
        );

        assert!(html.contains("class=\"vlt-mermaid-error\""));
        assert!(html.contains("not a real mermaid diagram ::::"));
        assert!(!html.contains("data:image/svg+xml;base64,"));
    }
}
