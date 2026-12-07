//! Mermaid fenced-block parsing and SVG rendering helpers.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, anyhow};
use gpui::{Hsla, Rgba};

use crate::components::svg_cache::{mark_svg_cache_hit, velin_cache_root};
use crate::theme::Theme;

/// Maximum semantic line count that retains the renderer's original size.
const SIMPLE_MERMAID_LINE_LIMIT: usize = 8;
/// Desired fraction of the editor column for more complex diagrams.
const MERMAID_COMPLEX_TARGET_WIDTH_RATIO: f32 = 0.9;
/// Largest diagram dimension relative to the viewport during upscaling.
const MERMAID_MAX_VIEWPORT_WIDTH_RATIO: f32 = 1.15;
/// Added complexity scale for each line beyond the simple-diagram limit.
const MERMAID_SCALE_PER_EXTRA_LINE: f32 = 0.035;
/// Upper bound on editor display scale.
const MERMAID_MAX_SCALE: f32 = 1.75;

/// Opening fence metadata for a Mermaid fenced code block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MermaidFence {
    /// Fence marker, either backtick or tilde.
    pub(crate) marker: char,
    /// Opening fence run length.
    pub(crate) len: usize,
}

/// Parsed Mermaid source preserved from Markdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MermaidSource {
    /// Full Markdown source, including the opening and closing fences.
    pub(crate) raw: String,
    /// Mermaid diagram source between the fences.
    pub(crate) body: String,
    /// The full info string after the opening fence.
    pub(crate) info: String,
}

/// Result of rendering a Mermaid diagram into an SVG cache file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MermaidSvgRender {
    /// Path to the SVG file consumed by GPUI's image element.
    pub(crate) path: PathBuf,
    /// SVG document content, used by export paths.
    pub(crate) svg: String,
    /// Concrete display width encoded into the cached SVG.
    pub(crate) display_width: f32,
    /// Concrete display height encoded into the cached SVG.
    pub(crate) display_height: f32,
    /// Scale applied to the renderer's intrinsic SVG size for editor display.
    pub(crate) display_scale: f32,
}

/// Concrete dimensions encoded into a display SVG.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MermaidSvgSize {
    /// Intrinsic SVG width.
    pub(crate) width: f32,
    /// Intrinsic SVG height.
    pub(crate) height: f32,
}

/// Theme-derived colours handed to the Mermaid renderer so diagrams match the
/// active editor theme instead of the renderer's fixed light palette.
///
/// All values are opaque `#rrggbb` strings; translucent theme tokens are
/// composited over the editor background first.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MermaidPalette {
    dark: bool,
    background: String,
    text: String,
    node_fill: String,
    node_border: String,
    line: String,
    secondary_fill: String,
    tertiary_fill: String,
    cluster_fill: String,
    cluster_border: String,
    note_fill: String,
    note_border: String,
}

impl MermaidPalette {
    /// Derives diagram colours from editor theme tokens.
    pub(crate) fn from_theme(theme: &Theme) -> Self {
        let c = &theme.colors;
        let bg = c.editor_background;
        let hex = |color: Hsla| css_hex_over(color, bg);
        Self {
            dark: theme.is_dark(),
            background: hex(bg),
            text: hex(c.text_default),
            node_fill: hex(c.code_bg),
            node_border: hex(c.table_border),
            line: hex(c.text_quote),
            secondary_fill: hex(c.table_header_bg),
            tertiary_fill: hex(c.table_cell_bg),
            cluster_fill: hex(c.source_mode_block_bg),
            cluster_border: hex(c.table_border),
            note_fill: hex(c.callout_note_bg),
            note_border: hex(c.callout_note_border),
        }
    }

    /// Short stable fingerprint mixed into cache keys so a theme switch
    /// renders (and caches) a separate SVG.
    pub(crate) fn fingerprint(&self) -> String {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    }

    /// Layout settings carrying colours the theme does not cover: the
    /// mindmap's stock branch colours are glaring pastels with dark text,
    /// so its branches use the pie tones of the theme instead.
    fn renderer_layout(&self) -> mermaid_rs_renderer::LayoutConfig {
        let mut layout = mermaid_rs_renderer::LayoutConfig::default();
        let branches = if self.dark {
            PIE_COLORS_DARK
        } else {
            PIE_COLORS_LIGHT
        }
        .map(str::to_string)
        .to_vec();
        // The branch lines in a stronger tone of their node's colour: in
        // the fill's own tone, pale on a light page, they hardly showed.
        let toward = if self.dark { 0xffffff } else { 0x000000 };
        layout.mindmap.section_line_colors = branches
            .iter()
            .map(|fill| mix_hex(fill, toward, if self.dark { 0.25 } else { 0.35 }))
            .collect();
        layout.mindmap.section_colors = branches;
        layout.mindmap.section_label_colors = vec![self.text.clone()];
        layout.mindmap.root_fill = Some(self.secondary_fill.clone());
        layout.mindmap.root_text = Some(self.text.clone());
        layout
    }

    fn renderer_theme(&self) -> mermaid_rs_renderer::Theme {
        // Start from the closest stock palette so the colours this palette
        // does not cover (git branches, pie slices) still suit the background.
        let mut theme = if self.dark {
            mermaid_rs_renderer::Theme::dark()
        } else {
            mermaid_rs_renderer::Theme::modern()
        };
        theme.background = self.background.clone();
        theme.primary_color = self.node_fill.clone();
        theme.primary_text_color = self.text.clone();
        theme.primary_border_color = self.node_border.clone();
        theme.line_color = self.line.clone();
        theme.secondary_color = self.secondary_fill.clone();
        theme.tertiary_color = self.tertiary_fill.clone();
        theme.edge_label_background = self.background.clone();
        theme.cluster_background = self.cluster_fill.clone();
        theme.cluster_border = self.cluster_border.clone();
        theme.sequence_actor_fill = self.node_fill.clone();
        theme.sequence_actor_border = self.node_border.clone();
        theme.sequence_actor_line = self.line.clone();
        theme.sequence_note_fill = self.note_fill.clone();
        theme.sequence_note_border = self.note_border.clone();
        theme.sequence_activation_fill = self.secondary_fill.clone();
        theme.sequence_activation_border = self.node_border.clone();
        theme.text_color = self.text.clone();
        theme.pie_title_text_color = self.text.clone();
        theme.pie_section_text_color = self.text.clone();
        theme.pie_legend_text_color = self.text.clone();
        theme.pie_stroke_color = self.background.clone();
        theme.pie_outer_stroke_color = self.node_border.clone();
        // The stock pie colours are near-black (dark) or near-white (light)
        // and hard to tell apart; these are mid tones that read on the theme
        // background and under the slice labels in the theme's text colour.
        theme.pie_colors = if self.dark {
            PIE_COLORS_DARK
        } else {
            PIE_COLORS_LIGHT
        }
        .map(str::to_string);
        theme
    }
}

/// Pie slice colours on dark themes (light slice labels).
const PIE_COLORS_DARK: [&str; 12] = [
    "#3d6fa5", "#c0712d", "#b8494f", "#3f8f89", "#4f8a43", "#a8892b", "#85598a", "#b85f77",
    "#7a5b45", "#5f6b78", "#2f7f9e", "#8a6fb8",
];

/// Pie slice colours on light themes (dark slice labels).
const PIE_COLORS_LIGHT: [&str; 12] = [
    "#9cc3e6", "#f5b97a", "#ef9a9a", "#92d0c9", "#a5d69a", "#e9cf6f", "#c9a7d6", "#f4b6c9",
    "#cdb39a", "#c3c8cf", "#8fd0e8", "#b9aef0",
];

/// Bumped when Velin changes rendered SVGs itself, so cached diagrams from
/// an older Velin are rendered again.
const RENDER_REVISION: u32 = 7;

/// `hex` (`#rrggbb`) moved by `amount` (0–1) towards the colour `toward`
/// (`0xrrggbb`); `hex` unchanged when it does not parse.
fn mix_hex(hex: &str, toward: u32, amount: f32) -> String {
    let Some(value) = hex
        .strip_prefix('#')
        .filter(|digits| digits.len() == 6)
        .and_then(|digits| u32::from_str_radix(digits, 16).ok())
    else {
        return hex.to_string();
    };
    let mut over = gpui::rgb(toward);
    over.a = amount.clamp(0.0, 1.0);
    css_hex_over(over.into(), gpui::rgb(value).into())
}

/// Formats `color` as opaque `#rrggbb`, compositing it over `background`
/// when it is translucent.
fn css_hex_over(color: Hsla, background: Hsla) -> String {
    let fg = Rgba::from(color);
    let bg = Rgba::from(background);
    let alpha = fg.a.clamp(0.0, 1.0);
    let channel =
        |f: f32, b: f32| ((f * alpha + b * (1.0 - alpha)).clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        channel(fg.r, bg.r),
        channel(fg.g, bg.g),
        channel(fg.b, bg.b)
    )
}

/// Returns true when a fenced code info string declares Mermaid content.
pub(crate) fn is_mermaid_info_string(info: Option<&str>) -> bool {
    info.and_then(|info| info.split_whitespace().next())
        .is_some_and(|first| {
            first.eq_ignore_ascii_case("mermaid") || first.eq_ignore_ascii_case("mmd")
        })
}

/// Parse a line as a Mermaid opening fence.
pub(crate) fn parse_mermaid_fence_start(line: &str) -> Option<MermaidFence> {
    let trimmed = strip_fence_indent(line)?.trim_end();
    let marker = trimmed.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }

    let len = trimmed.chars().take_while(|ch| *ch == marker).count();
    if len < 3 {
        return None;
    }

    let info = trimmed[marker.len_utf8() * len..].trim();
    if marker == '`' && info.contains('`') {
        return None;
    }

    is_mermaid_info_string((!info.is_empty()).then_some(info))
        .then_some(MermaidFence { marker, len })
}

/// Returns true when `line` closes the given Mermaid fence.
pub(crate) fn is_mermaid_closing_fence(line: &str, fence: MermaidFence) -> bool {
    let Some(trimmed) = strip_fence_indent(line).map(str::trim_end) else {
        return false;
    };
    if !trimmed.starts_with(fence.marker) {
        return false;
    }

    let len = trimmed.chars().take_while(|ch| *ch == fence.marker).count();
    len >= fence.len && trimmed[fence.marker.len_utf8() * len..].trim().is_empty()
}

/// Parse raw fenced Markdown into the Mermaid diagram source it contains.
pub(crate) fn parse_mermaid_fence_source(raw: &str) -> Option<MermaidSource> {
    let raw = raw.trim_matches('\n').to_string();
    let lines = raw.split('\n').collect::<Vec<_>>();
    if lines.len() < 2 {
        return None;
    }

    let opening = strip_fence_indent(lines[0])?.trim_end();
    let fence = parse_mermaid_fence_start(opening)?;
    let info = opening[fence.marker.len_utf8() * fence.len..]
        .trim()
        .to_string();
    if !is_mermaid_closing_fence(lines.last()?, fence) {
        return None;
    }

    let body = lines[1..lines.len() - 1].join("\n");
    Some(MermaidSource { raw, body, info })
}

/// Render Mermaid source into a cached SVG sized for editor display.
pub(crate) fn render_mermaid_svg_for_display(
    source: &MermaidSource,
    palette: &MermaidPalette,
    available_width: f32,
    viewport_width: f32,
) -> anyhow::Result<MermaidSvgRender> {
    render_mermaid_svg_for_display_with(
        source,
        palette,
        available_width,
        viewport_width,
        render_mermaid_raw,
    )
}

/// Reuses base and scaled SVG caches with an injectable renderer.
fn render_mermaid_svg_for_display_with(
    source: &MermaidSource,
    palette: &MermaidPalette,
    available_width: f32,
    viewport_width: f32,
    renderer: MermaidRenderer,
) -> anyhow::Result<MermaidSvgRender> {
    let base_key = mermaid_cache_key(&source.body, palette);
    let base_path = mermaid_base_cache_path(&base_key)?;
    let base_svg = render_mermaid_to_svg_cached_with(&source.body, palette, &base_path, renderer)?;
    let intrinsic = mermaid_svg_intrinsic_size(&base_svg)?;
    let scale = mermaid_display_scale(
        &source.body,
        intrinsic.width,
        intrinsic.height,
        available_width,
        viewport_width,
    );

    let display_key = mermaid_display_cache_key(&source.body, palette, scale);
    let display_path = mermaid_display_cache_path(&display_key)?;
    if display_path.exists() {
        mark_svg_cache_hit(&display_path);
        let svg = fs::read_to_string(&display_path).with_context(|| {
            format!(
                "failed to read Mermaid display SVG cache '{}'",
                display_path.display()
            )
        })?;
        let size = mermaid_svg_intrinsic_size(&svg)?;
        return Ok(MermaidSvgRender {
            path: display_path,
            svg,
            display_width: size.width,
            display_height: size.height,
            display_scale: scale,
        });
    }

    let (svg, size) = scale_mermaid_svg_for_display(&base_svg, scale)?;
    fs::write(&display_path, &svg).with_context(|| {
        format!(
            "failed to write Mermaid display SVG cache '{}'",
            display_path.display()
        )
    })?;
    Ok(MermaidSvgRender {
        path: display_path,
        svg,
        display_width: size.width,
        display_height: size.height,
        display_scale: scale,
    })
}

/// Render a Mermaid diagram body into cached SVG text.
pub(crate) fn render_mermaid_to_svg(
    source: &str,
    palette: &MermaidPalette,
) -> anyhow::Result<String> {
    let key = mermaid_cache_key(source, palette);
    let path = mermaid_base_cache_path(&key)?;
    render_mermaid_to_svg_cached_with(source, palette, &path, render_mermaid_raw)
}

/// Renderer callback used by the base SVG cache and its tests.
type MermaidRenderer = fn(&str, &MermaidPalette) -> anyhow::Result<String>;

/// Reads a cached base SVG or renders and writes one on a cache miss.
fn render_mermaid_to_svg_cached_with(
    source: &str,
    palette: &MermaidPalette,
    path: &Path,
    renderer: MermaidRenderer,
) -> anyhow::Result<String> {
    if path.exists() {
        mark_svg_cache_hit(path);
        return fs::read_to_string(path).with_context(|| {
            format!("failed to read Mermaid base SVG cache '{}'", path.display())
        });
    }

    let svg = renderer(source, palette)?;
    fs::write(path, &svg).with_context(|| {
        format!(
            "failed to write Mermaid base SVG cache '{}'",
            path.display()
        )
    })?;
    Ok(svg)
}

/// Renders supported Mermaid syntax, rejecting renderer-produced error SVGs.
fn render_mermaid_raw(source: &str, palette: &MermaidPalette) -> anyhow::Result<String> {
    if !looks_like_supported_mermaid_source(source) {
        return Err(anyhow::anyhow!("unsupported Mermaid diagram"));
    }
    let options = mermaid_rs_renderer::RenderOptions {
        theme: palette.renderer_theme(),
        layout: palette.renderer_layout(),
    };
    let svg = mermaid_rs_renderer::render_with_options(source, options)
        .map_err(|err| anyhow::anyhow!("{err}"))?;
    if svg.contains("class=\"error-text\"") || svg.contains("Syntax error in text") {
        return Err(anyhow::anyhow!("Mermaid syntax error"));
    }
    Ok(svg)
}

/// Stable cache key for Mermaid content rendered with the given palette.
pub(crate) fn mermaid_cache_key(source: &str, palette: &MermaidPalette) -> String {
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    palette.fingerprint().hash(&mut hasher);
    RENDER_REVISION.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Stable cache key for editor display SVG content, palette and scale.
pub(crate) fn mermaid_display_cache_key(
    source: &str,
    palette: &MermaidPalette,
    scale: f32,
) -> String {
    let mut hasher = DefaultHasher::new();
    mermaid_cache_key(source, palette).hash(&mut hasher);
    scale.max(0.1).to_bits().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Counts diagram lines that materially contribute to rendered complexity.
pub(crate) fn semantic_mermaid_line_count(source: &str) -> usize {
    let mut in_frontmatter = false;
    source
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return false;
            }
            if trimmed == "---" {
                in_frontmatter = !in_frontmatter;
                return false;
            }
            !(in_frontmatter || trimmed.starts_with("%%"))
        })
        .count()
}

/// Display scale used by the editor for rendered Mermaid diagrams.
pub(crate) fn mermaid_display_scale(
    source: &str,
    intrinsic_width: f32,
    intrinsic_height: f32,
    available_width: f32,
    viewport_width: f32,
) -> f32 {
    let line_count = semantic_mermaid_line_count(source);
    if line_count <= SIMPLE_MERMAID_LINE_LIMIT {
        return 1.0;
    }

    let intrinsic_width = intrinsic_width.max(1.0);
    let intrinsic_height = intrinsic_height.max(1.0);
    let available_width = available_width.max(1.0);
    let viewport_width = viewport_width.max(available_width);
    let extra_lines = line_count.saturating_sub(SIMPLE_MERMAID_LINE_LIMIT) as f32;

    let complexity_scale = (1.0 + extra_lines * MERMAID_SCALE_PER_EXTRA_LINE)
        .max(1.0)
        .min(MERMAID_MAX_SCALE);
    let target_column_width = available_width * MERMAID_COMPLEX_TARGET_WIDTH_RATIO;
    let column_fit_scale = if intrinsic_width < target_column_width {
        target_column_width / intrinsic_width
    } else {
        1.0
    };
    let viewport_limit_scale =
        (viewport_width * MERMAID_MAX_VIEWPORT_WIDTH_RATIO / intrinsic_width).max(1.0);
    let height_sanity_scale =
        (viewport_width * MERMAID_MAX_VIEWPORT_WIDTH_RATIO / intrinsic_height).max(1.0);

    complexity_scale
        .max(column_fit_scale)
        .min(viewport_limit_scale)
        .min(height_sanity_scale)
        .min(MERMAID_MAX_SCALE)
        .max(1.0)
}

/// Removes up to three leading spaces from a Markdown fence line.
fn strip_fence_indent(line: &str) -> Option<&str> {
    let indent = line.bytes().take_while(|byte| *byte == b' ').count();
    (indent <= 3).then_some(&line[indent..])
}

/// Rewrites the root SVG element so GPUI sees the intended intrinsic size.
pub(crate) fn scale_mermaid_svg_for_display(
    svg: &str,
    scale: f32,
) -> anyhow::Result<(String, MermaidSvgSize)> {
    let scale = scale.max(0.1);
    let (start, end) = svg_root_tag_range(svg)?;
    let root_tag = &svg[start..end];
    let base_size = svg_root_size(root_tag)?;
    let size = MermaidSvgSize {
        width: (base_size.width * scale).max(1.0),
        height: (base_size.height * scale).max(1.0),
    };
    let rewritten_root = rewrite_svg_root_tag(root_tag, size)?;
    let mut rewritten = String::with_capacity(svg.len() + 48);
    rewritten.push_str(&svg[..start]);
    rewritten.push_str(&rewritten_root);
    rewritten.push_str(&svg[end..]);
    Ok((rewritten, size))
}

/// Reads intrinsic dimensions from an SVG root tag.
fn mermaid_svg_intrinsic_size(svg: &str) -> anyhow::Result<MermaidSvgSize> {
    let (start, end) = svg_root_tag_range(svg)?;
    svg_root_size(&svg[start..end])
}

/// Locates the SVG opening tag while respecting quoted `>` characters.
fn svg_root_tag_range(svg: &str) -> anyhow::Result<(usize, usize)> {
    let start = svg
        .find("<svg")
        .ok_or_else(|| anyhow!("Mermaid renderer output did not contain an SVG root"))?;
    let bytes = svg.as_bytes();
    let mut quote = None;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active_quote) = quote {
            if byte == active_quote {
                quote = None;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if byte == b'>' {
            return Ok((start, index + 1));
        }
        index += 1;
    }
    Err(anyhow!(
        "Mermaid renderer output had an unterminated SVG root tag"
    ))
}

/// Prefers `viewBox` dimensions, falling back to root width and height.
fn svg_root_size(root_tag: &str) -> anyhow::Result<MermaidSvgSize> {
    if let Some(view_box) = svg_root_attr(root_tag, "viewBox")
        && let Some(size) = parse_view_box_size(&view_box)
    {
        return Ok(size);
    }

    let width = svg_root_attr(root_tag, "width")
        .and_then(|value| parse_svg_length(&value))
        .ok_or_else(|| anyhow!("Mermaid SVG root did not expose a usable width"))?;
    let height = svg_root_attr(root_tag, "height")
        .and_then(|value| parse_svg_length(&value))
        .ok_or_else(|| anyhow!("Mermaid SVG root did not expose a usable height"))?;
    Ok(MermaidSvgSize { width, height })
}

/// Parses the positive-clamped width and height from a four-value viewBox.
fn parse_view_box_size(view_box: &str) -> Option<MermaidSvgSize> {
    let values = view_box
        .split(|ch: char| ch.is_ascii_whitespace() || ch == ',')
        .filter(|part| !part.is_empty())
        .map(str::parse::<f32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    (values.len() == 4 && values[2].is_finite() && values[3].is_finite()).then_some(
        MermaidSvgSize {
            width: values[2].max(1.0),
            height: values[3].max(1.0),
        },
    )
}

/// Parses a positive numeric SVG length, ignoring any unit suffix.
fn parse_svg_length(value: &str) -> Option<f32> {
    let value = value.trim();
    let end = value
        .char_indices()
        .take_while(|(_, ch)| ch.is_ascii_digit() || matches!(ch, '.' | '-' | '+' | 'e' | 'E'))
        .map(|(index, ch)| index + ch.len_utf8())
        .last()?;
    let parsed = value[..end].parse::<f32>().ok()?;
    (parsed.is_finite() && parsed > 0.0).then_some(parsed)
}

/// Returns a root attribute's value using case-insensitive name matching.
fn svg_root_attr(root_tag: &str, attr_name: &str) -> Option<String> {
    svg_root_attrs(root_tag)
        .into_iter()
        .find(|attr| attr.name.eq_ignore_ascii_case(attr_name))
        .and_then(|attr| attr.value)
}

/// Replaces responsive root sizing with explicit display dimensions.
fn rewrite_svg_root_tag(root_tag: &str, size: MermaidSvgSize) -> anyhow::Result<String> {
    let attrs = svg_root_attrs(root_tag)
        .into_iter()
        .filter(|attr| {
            !["width", "height", "style"]
                .iter()
                .any(|name| attr.name.eq_ignore_ascii_case(name))
        })
        .map(|attr| attr.raw)
        .collect::<Vec<_>>();

    let mut rewritten = String::from("<svg");
    for attr in attrs {
        rewritten.push(' ');
        rewritten.push_str(attr.trim());
    }
    rewritten.push_str(&format!(
        " width=\"{:.3}\" height=\"{:.3}\">",
        size.width, size.height
    ));
    Ok(rewritten)
}

/// Parsed root attribute with its original source text.
#[derive(Debug)]
struct SvgRootAttr {
    /// Attribute name used for filtering and lookup.
    name: String,
    /// Parsed value, when the attribute has an assignment.
    value: Option<String>,
    /// Original attribute text retained when rewriting the root.
    raw: String,
}

/// Parses SVG root attributes, retaining their original text and values.
fn svg_root_attrs(root_tag: &str) -> Vec<SvgRootAttr> {
    let Some(mut index) = root_tag.find("<svg").map(|index| index + "<svg".len()) else {
        return Vec::new();
    };
    let end = root_tag.rfind('>').unwrap_or(root_tag.len());
    let bytes = root_tag.as_bytes();
    let mut attrs = Vec::new();

    while index < end {
        while index < end && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= end || bytes[index] == b'/' {
            break;
        }

        let attr_start = index;
        while index < end
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'/'
        {
            index += 1;
        }
        let name = root_tag[attr_start..index].to_string();
        if name.is_empty() {
            break;
        }

        while index < end && bytes[index].is_ascii_whitespace() {
            index += 1;
        }

        let mut value = None;
        if index < end && bytes[index] == b'=' {
            index += 1;
            while index < end && bytes[index].is_ascii_whitespace() {
                index += 1;
            }

            if index < end && (bytes[index] == b'"' || bytes[index] == b'\'') {
                let quote = bytes[index];
                index += 1;
                let value_start = index;
                while index < end && bytes[index] != quote {
                    index += 1;
                }
                value = Some(root_tag[value_start..index].to_string());
                if index < end {
                    index += 1;
                }
            } else {
                let value_start = index;
                while index < end && !bytes[index].is_ascii_whitespace() && bytes[index] != b'/' {
                    index += 1;
                }
                value = Some(root_tag[value_start..index].to_string());
            }
        }

        let raw = root_tag[attr_start..index].trim().to_string();
        attrs.push(SvgRootAttr { name, value, raw });
    }

    attrs
}

/// Creates the per-user Mermaid cache, falling back to the temp directory.
fn mermaid_cache_dir() -> anyhow::Result<PathBuf> {
    let dir = velin_cache_root().join("mermaid-svg");
    fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create Mermaid SVG cache '{}'", dir.display()))?;
    Ok(dir)
}

/// Returns a base-render SVG path for a content hash.
fn mermaid_base_cache_path(key: &str) -> anyhow::Result<PathBuf> {
    mermaid_cache_file_path("base", key)
}

/// Returns a scaled-display SVG path for a content-and-scale hash.
fn mermaid_display_cache_path(key: &str) -> anyhow::Result<PathBuf> {
    mermaid_cache_file_path("display", key)
}

/// Creates a cache subdirectory and returns its keyed SVG path.
fn mermaid_cache_file_path(kind: &str, key: &str) -> anyhow::Result<PathBuf> {
    let dir = mermaid_cache_dir()?.join(kind);
    fs::create_dir_all(&dir).with_context(|| {
        format!(
            "failed to create Mermaid {kind} SVG cache '{}'",
            dir.display()
        )
    })?;
    Ok(dir.join(format!("{key}.svg")))
}

/// Checks the first non-comment diagram line for a supported Mermaid kind.
fn looks_like_supported_mermaid_source(source: &str) -> bool {
    let mut in_frontmatter = false;
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "---" {
            in_frontmatter = !in_frontmatter;
            continue;
        }
        if in_frontmatter || trimmed.starts_with("%%") {
            continue;
        }

        let lower = trimmed.to_ascii_lowercase();
        return [
            "sequencediagram",
            "classdiagram",
            "statediagram",
            "erdiagram",
            "pie",
            "mindmap",
            "journey",
            "timeline",
            "gantt",
            "requirementdiagram",
            "gitgraph",
            "c4",
            "sankey",
            "quadrantchart",
            "zenuml",
            "block",
            "packet",
            "kanban",
            "architecture",
            "radar",
            "treemap",
            "xychart",
            "flowchart",
            "graph",
        ]
        .iter()
        .any(|prefix| lower.starts_with(prefix));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    static TEST_RENDERER_CALLS: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();

    fn test_renderer(source: &str, palette: &MermaidPalette) -> anyhow::Result<String> {
        let calls = TEST_RENDERER_CALLS.get_or_init(|| Mutex::new(HashMap::new()));
        let mut calls = calls.lock().expect("renderer calls mutex poisoned");
        *calls.entry(source.to_string()).or_default() += 1;
        drop(calls);
        render_mermaid_raw(source, palette)
    }

    fn dark_palette() -> MermaidPalette {
        MermaidPalette::from_theme(&Theme::default_theme())
    }

    fn reset_renderer_calls(source: &str) {
        let calls = TEST_RENDERER_CALLS.get_or_init(|| Mutex::new(HashMap::new()));
        calls
            .lock()
            .expect("renderer calls mutex poisoned")
            .remove(source);
    }

    fn renderer_calls(source: &str) -> usize {
        let calls = TEST_RENDERER_CALLS.get_or_init(|| Mutex::new(HashMap::new()));
        calls
            .lock()
            .expect("renderer calls mutex poisoned")
            .get(source)
            .copied()
            .unwrap_or(0)
    }

    fn unique_mermaid_source(label: &str) -> MermaidSource {
        MermaidSource {
            raw: format!("```mermaid\nflowchart LR\nA[{}] --> B\n```", label),
            body: format!("flowchart LR\nA[{}] --> B", label),
            info: "mermaid".to_string(),
        }
    }

    fn remove_cache_file(path: &Path) {
        if path.exists() {
            fs::remove_file(path).expect("remove cache file");
        }
    }

    #[test]
    fn detects_mermaid_info_string() {
        assert!(is_mermaid_info_string(Some("mermaid")));
        assert!(is_mermaid_info_string(Some("MMD title")));
        assert!(!is_mermaid_info_string(Some("rust")));
        assert!(!is_mermaid_info_string(None));
    }

    #[test]
    fn parses_backtick_mermaid_fence() {
        let parsed = parse_mermaid_fence_source("```mermaid\nflowchart LR\nA --> B\n```")
            .expect("mermaid fence");
        assert_eq!(parsed.info, "mermaid");
        assert_eq!(parsed.body, "flowchart LR\nA --> B");
    }

    #[test]
    fn parses_tilde_mmd_fence() {
        let parsed = parse_mermaid_fence_source("~~~MMD\nflowchart LR\nA --> B\n~~~")
            .expect("mermaid fence");
        assert_eq!(parsed.info, "MMD");
        assert_eq!(parsed.body, "flowchart LR\nA --> B");
    }

    #[test]
    fn rejects_unclosed_mermaid_fence() {
        assert!(parse_mermaid_fence_source("```mermaid\nflowchart LR").is_none());
    }

    #[test]
    fn cache_key_changes_with_source() {
        let palette = dark_palette();
        assert_ne!(
            mermaid_cache_key("flowchart LR\nA --> B", &palette),
            mermaid_cache_key("flowchart LR\nA --> C", &palette)
        );
    }

    #[test]
    fn cache_key_changes_with_theme_palette() {
        let source = "flowchart LR\nA --> B";
        let dark = dark_palette();
        let light = MermaidPalette::from_theme(&Theme::light_theme());
        assert_ne!(dark.fingerprint(), light.fingerprint());
        assert_ne!(
            mermaid_cache_key(source, &dark),
            mermaid_cache_key(source, &light)
        );
        assert_ne!(
            mermaid_display_cache_key(source, &dark, 1.0),
            mermaid_display_cache_key(source, &light, 1.0)
        );
    }

    #[test]
    fn palette_uses_opaque_theme_colours() {
        let theme = Theme::night_theme();
        let palette = MermaidPalette::from_theme(&theme);
        assert!(palette.dark);
        assert_eq!(palette.background, "#2b3038");
        assert_eq!(palette.text, "#d8dde4");
        // Translucent callout tint is composited over the page background.
        assert_eq!(palette.note_fill.len(), 7);
        assert_ne!(palette.note_fill, palette.background);
    }

    #[test]
    fn css_hex_composites_translucent_colours() {
        let white = Hsla::from(gpui::rgba(0xffffffff));
        let black = Hsla::from(gpui::rgba(0x000000ff));
        assert_eq!(css_hex_over(white, black), "#ffffff");
        assert_eq!(
            css_hex_over(Hsla::from(gpui::rgba(0xffffff80)), black),
            "#808080"
        );
    }

    #[test]
    fn rendered_svg_uses_theme_background_and_text() {
        let palette = MermaidPalette::from_theme(&Theme::night_theme());
        let svg = render_mermaid_raw("flowchart LR\nA[Start] --> B[End]", &palette).expect("svg");
        assert!(svg.contains(&palette.background), "background missing");
        assert!(svg.contains(&palette.node_fill), "node fill missing");
        assert!(!svg.contains("#FFFFFF\""));
    }

    #[test]
    fn semantic_line_count_ignores_comments_blank_lines_and_frontmatter() {
        let source = "---\ntitle: Demo\n---\nflowchart LR\n%% comment\n\nA --> B\nB --> C";
        assert_eq!(semantic_mermaid_line_count(source), 3);
    }

    #[test]
    fn display_scale_uses_intrinsic_size_and_caps_growth() {
        let simple = "flowchart LR\nA --> B\nB --> C";
        assert_eq!(
            mermaid_display_scale(simple, 240.0, 120.0, 720.0, 960.0),
            1.0
        );

        let complex = std::iter::once("flowchart LR".to_string())
            .chain((0..20).map(|index| format!("A{index} --> A{}", index + 1)))
            .collect::<Vec<_>>()
            .join("\n");
        let scale = mermaid_display_scale(&complex, 260.0, 140.0, 720.0, 960.0);
        assert!(scale > 1.0);
        assert!(scale <= MERMAID_MAX_SCALE);
        assert!(260.0 * scale <= 960.0 * MERMAID_MAX_VIEWPORT_WIDTH_RATIO);
    }

    #[test]
    fn display_scale_does_not_overgrow_already_wide_diagrams() {
        let complex = std::iter::once("flowchart LR".to_string())
            .chain((0..30).map(|index| format!("A{index} --> A{}", index + 1)))
            .collect::<Vec<_>>()
            .join("\n");
        let scale = mermaid_display_scale(&complex, 1400.0, 400.0, 720.0, 960.0);

        assert_eq!(scale, 1.0);
    }

    #[test]
    fn display_cache_key_changes_with_scale() {
        let source = "flowchart LR\nA --> B";
        assert_ne!(
            mermaid_display_cache_key(source, &dark_palette(), 1.0),
            mermaid_display_cache_key(source, &dark_palette(), 2.0)
        );
    }

    #[test]
    fn display_svg_scaling_rewrites_root_dimensions() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" viewBox="0 0 100 50"><rect width="100" height="50"/></svg>"#;
        let (scaled, size) = scale_mermaid_svg_for_display(svg, 2.0).expect("scaled svg");

        assert_eq!(
            size,
            MermaidSvgSize {
                width: 200.0,
                height: 100.0
            }
        );
        assert!(scaled.contains(r#"width="200.000""#));
        assert!(scaled.contains(r#"height="100.000""#));
        assert!(scaled.contains(r#"viewBox="0 0 100 50""#));
    }

    #[test]
    fn display_svg_scaling_removes_responsive_root_attrs() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100%" style="max-width: 240px; aspect-ratio: 2;" viewBox="0 0 120 60"><text>x</text></svg>"#;
        let (scaled, size) = scale_mermaid_svg_for_display(svg, 1.5).expect("scaled svg");

        assert_eq!(
            size,
            MermaidSvgSize {
                width: 180.0,
                height: 90.0
            }
        );
        let root = &scaled[..scaled.find('>').unwrap()];
        assert!(root.contains(r#"width="180.000""#));
        assert!(root.contains(r#"height="90.000""#));
        assert!(!root.contains("100%"));
        assert!(!root.contains("max-width"));
        assert!(!root.contains("style="));
    }

    #[test]
    fn renders_basic_flowchart_svg() {
        let svg = render_mermaid_to_svg("flowchart LR\nA --> B", &dark_palette()).expect("svg");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
    }

    #[test]
    fn display_render_uses_scaled_intrinsic_size() {
        let source =
            parse_mermaid_fence_source("```mermaid\nflowchart LR\nA --> B\n```").expect("source");
        let rendered = render_mermaid_svg_for_display(&source, &dark_palette(), 720.0, 960.0)
            .expect("display svg");

        assert!(rendered.display_width > 1.0);
        assert!(rendered.display_height > 1.0);
        assert!(rendered.display_scale >= 1.0);
        assert!(
            rendered
                .svg
                .contains(&format!("width=\"{:.3}\"", rendered.display_width))
        );
        assert!(
            rendered
                .svg
                .contains(&format!("height=\"{:.3}\"", rendered.display_height))
        );
        assert!(rendered.path.exists());
    }

    #[test]
    fn invalid_mermaid_returns_error() {
        assert!(render_mermaid_to_svg("not a real mermaid diagram ::::", &dark_palette()).is_err());
    }

    #[test]
    fn display_cache_hit_does_not_call_renderer_again() {
        let source = unique_mermaid_source("display-cache-hit-does-not-call-renderer-again");
        let base_key = mermaid_cache_key(&source.body, &dark_palette());
        let base_path = mermaid_base_cache_path(&base_key).expect("base path");
        remove_cache_file(&base_path);

        reset_renderer_calls(&source.body);
        let first = render_mermaid_svg_for_display_with(
            &source,
            &dark_palette(),
            720.0,
            960.0,
            test_renderer,
        )
        .expect("first render");
        assert_eq!(renderer_calls(&source.body), 1);
        let display_path = first.path.clone();

        let second = render_mermaid_svg_for_display_with(
            &source,
            &dark_palette(),
            720.0,
            960.0,
            test_renderer,
        )
        .expect("cached render");
        assert_eq!(renderer_calls(&source.body), 1);
        assert_eq!(second.path, display_path);
        assert_eq!(second.display_width, first.display_width);
        assert_eq!(second.display_height, first.display_height);

        remove_cache_file(&display_path);
        remove_cache_file(&base_path);
    }

    #[test]
    fn display_cache_miss_reuses_base_cache() {
        let source = unique_mermaid_source("display-cache-miss-reuses-base-cache");
        let base_key = mermaid_cache_key(&source.body, &dark_palette());
        let base_path = mermaid_base_cache_path(&base_key).expect("base path");
        remove_cache_file(&base_path);

        reset_renderer_calls(&source.body);
        let first = render_mermaid_svg_for_display_with(
            &source,
            &dark_palette(),
            720.0,
            960.0,
            test_renderer,
        )
        .expect("first render");
        assert_eq!(renderer_calls(&source.body), 1);
        remove_cache_file(&first.path);

        let second = render_mermaid_svg_for_display_with(
            &source,
            &dark_palette(),
            720.0,
            960.0,
            test_renderer,
        )
        .expect("display rebuild");
        assert_eq!(renderer_calls(&source.body), 1);
        assert!(second.path.exists());
        assert_eq!(second.display_width, first.display_width);
        assert_eq!(second.display_height, first.display_height);

        remove_cache_file(&second.path);
        remove_cache_file(&base_path);
    }

    #[test]
    fn display_scale_change_reuses_base_cache_with_new_display_file() {
        let source = unique_mermaid_source("display-scale-change-reuses-base-cache");
        let base_key = mermaid_cache_key(&source.body, &dark_palette());
        let base_path = mermaid_base_cache_path(&base_key).expect("base path");
        remove_cache_file(&base_path);

        reset_renderer_calls(&source.body);
        let narrow = render_mermaid_svg_for_display_with(
            &source,
            &dark_palette(),
            240.0,
            320.0,
            test_renderer,
        )
        .expect("narrow render");
        assert_eq!(renderer_calls(&source.body), 1);

        let wide = render_mermaid_svg_for_display_with(
            &source,
            &dark_palette(),
            900.0,
            1200.0,
            test_renderer,
        )
        .expect("wide render");
        assert_eq!(renderer_calls(&source.body), 1);
        assert!(wide.path.exists());

        remove_cache_file(&narrow.path);
        remove_cache_file(&wide.path);
        remove_cache_file(&base_path);
    }

    #[test]
    fn pie_slices_use_mid_tones_on_both_themes() {
        let luminance = |hex: &str| {
            let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap() as f32;
            (0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)) / 255.0
        };
        let dark = dark_palette().renderer_theme();
        let light = MermaidPalette::from_theme(&Theme::light_theme()).renderer_theme();
        // Neither near-black slices on a dark page nor near-white on a light one.
        assert!(dark.pie_colors.iter().all(|color| luminance(color) > 0.25));
        assert!(light.pie_colors.iter().all(|color| luminance(color) < 0.85));
    }

    #[test]
    fn er_end_symbols_point_away_from_both_entities() {
        let source = "erDiagram\n    KUNDE ||--o{ BESTELLUNG : gibt\n    BESTELLUNG ||--|{ POSTEN : enthaelt\n    POSTEN }o--o| ARTIKEL : nennt";
        let svg = render_mermaid_raw(source, &dark_palette()).expect("ER renders");
        // Every symbol is drawn outward from its box, none behind it.
        assert!(!svg.contains("<path d=\"M 0 -6 L 0 6 M 5 -6 L 5 6\""));
        assert!(!svg.contains("cx=\"-4\""));
        assert!(svg.contains("<path d=\"M 4 -6 L 4 6 M 9 -6 L 9 6\""));
        // Each of the three edges is drawn top to bottom (rotate 90); its far
        // end is turned round.
        assert_eq!(svg.matches("rotate(270.00)").count(), 3);
        assert_eq!(svg.matches("rotate(90.00)").count(), 3);
    }

    #[test]
    fn gantt_labels_that_do_not_fit_sit_next_to_their_bar() {
        // A short task after a long one: its bar is too narrow for the label.
        let source = "gantt\n    dateFormat YYYY-MM-DD\n    section Umbau\n    Theke :a1, 2026-12-01, 17d\n    section Start\n    Probebetrieb :2026-12-18, 4d";
        let svg = render_mermaid_raw(source, &dark_palette()).expect("gantt renders");
        let attr = |tag: &str, name: &str| -> f32 {
            let start = tag.find(&format!("{name}=\"")).expect(name) + name.len() + 2;
            tag[start..start + tag[start..].find('"').unwrap()]
                .parse()
                .unwrap()
        };
        let label = svg.find(">Probebetrieb<").expect("label");
        let text = &svg[svg[..label].rfind("<text ").unwrap()..label];
        let bar = &svg[svg[..label].rfind("<rect ").unwrap()..];
        // Right of the bar's end, not in a column at the left edge.
        assert!(attr(text, "x") > attr(bar, "x") + attr(bar, "width"));
    }

    #[test]
    fn sequence_self_messages_get_room_for_their_loop() {
        let source = "sequenceDiagram\n    A->>A: selbst\n    A->>B: weiter";
        let graph = mermaid_rs_renderer::parse_mermaid(source)
            .expect("parses")
            .graph;
        let layout = mermaid_rs_renderer::compute_layout(
            &graph,
            &mermaid_rs_renderer::Theme::modern(),
            &mermaid_rs_renderer::LayoutConfig::default(),
        );
        let loop_bottom = layout.edges[0]
            .points
            .iter()
            .map(|point| point.1)
            .fold(f32::MIN, f32::max);
        let next = layout.edges[1].points[0].1;
        assert!(
            next > loop_bottom,
            "next message at {next}, loop to {loop_bottom}"
        );
    }

    #[test]
    fn sequence_frames_enclose_self_message_loops() {
        let source = "sequenceDiagram\n    A->>B: hin\n    alt ja\n    B->>B: selbst\n    else nein\n    B->>A: zurück\n    end";
        let graph = mermaid_rs_renderer::parse_mermaid(source)
            .expect("parses")
            .graph;
        let layout = mermaid_rs_renderer::compute_layout(
            &graph,
            &mermaid_rs_renderer::Theme::modern(),
            &mermaid_rs_renderer::LayoutConfig::default(),
        );
        let mermaid_rs_renderer::layout::DiagramData::Sequence(sequence) = &layout.diagram else {
            panic!("a sequence diagram");
        };
        let frame = &sequence.frames[0];
        let self_loop = &layout.edges[1].points;
        let loop_right = self_loop.iter().map(|p| p.0).fold(f32::MIN, f32::max);
        let loop_bottom = self_loop.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        assert!(
            frame.x + frame.width > loop_right,
            "frame ends left of the loop"
        );
        // The else line runs below the loop, not through it.
        assert!(
            frame.dividers[0] > loop_bottom,
            "{:?} vs {loop_bottom}",
            frame.dividers
        );
        assert!(frame.y + frame.height > loop_bottom);
    }

    #[test]
    fn mindmap_branches_use_the_theme_tones() {
        let layout = dark_palette().renderer_layout();
        assert_eq!(layout.mindmap.section_colors[0], PIE_COLORS_DARK[0]);
        assert_eq!(layout.mindmap.section_label_colors.len(), 1);
        // Lines stand out from their node's fill: lighter on dark pages.
        assert_ne!(layout.mindmap.section_line_colors[0], PIE_COLORS_DARK[0]);
        assert_eq!(mix_hex("#3d6fa5", 0xffffff, 0.0), "#3d6fa5");
        assert_eq!(mix_hex("#000000", 0xffffff, 0.5), "#808080");
        let light = MermaidPalette::from_theme(&Theme::light_theme()).renderer_layout();
        assert_eq!(light.mindmap.section_colors[0], PIE_COLORS_LIGHT[0]);
        assert_ne!(light.mindmap.section_line_colors[0], PIE_COLORS_LIGHT[0]);
    }

    #[test]
    fn er_relationship_lines_leave_room_for_their_end_symbols() {
        let source = "erDiagram\n    KUNDE ||--o{ BESTELLUNG : gibt";
        let graph = mermaid_rs_renderer::parse_mermaid(source)
            .expect("parses")
            .graph;
        let layout = mermaid_rs_renderer::compute_layout(
            &graph,
            &mermaid_rs_renderer::Theme::modern(),
            &mermaid_rs_renderer::LayoutConfig::default(),
        );
        let points = &layout.edges[0].points;
        let (start, end) = (points[0], points[points.len() - 1]);
        let length = ((end.0 - start.0).powi(2) + (end.1 - start.1).powi(2)).sqrt();
        // The label (about 28 px) plus up to 20 px of symbols at each end.
        assert!(length >= 70.0, "line of {length} px");
    }

    #[test]
    fn er_lines_left_to_right_fit_long_labels_and_symbols() {
        let source =
            "erDiagram\n    direction LR\n    KUNDE ||--o{ BESTELLUNG : \"gibt regelmäßig auf\"";
        let graph = mermaid_rs_renderer::parse_mermaid(source)
            .expect("parses")
            .graph;
        let layout = mermaid_rs_renderer::compute_layout(
            &graph,
            &mermaid_rs_renderer::Theme::modern(),
            &mermaid_rs_renderer::LayoutConfig::default(),
        );
        let edge = &layout.edges[0];
        let points = &edge.points;
        let (start, end) = (points[0], points[points.len() - 1]);
        let length = (end.0 - start.0).abs();
        let label = edge.label.as_ref().expect("labelled").width;
        // The label along the line, plus up to 20 px of symbols at each end.
        assert!(
            length >= label + 40.0,
            "line of {length} px, label {label} px"
        );
    }
}
