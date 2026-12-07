//! LaTeX display-math parsing and RaTeX SVG rendering helpers.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use anyhow::{Context as _, anyhow};
use gpui::{Hsla, Rgba};

use crate::components::svg_cache::{mark_svg_cache_hit, velin_cache_root};

/// Display-math font multiplier relative to body text.
const DISPLAY_MATH_SCALE: f32 = 1.25;
/// Inline-math font multiplier relative to body text.
const INLINE_MATH_SCALE: f32 = 1.12;

/// Parsed display-math source preserved from Markdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DisplayMathSource {
    /// Full Markdown source, including `$$` delimiters.
    pub(crate) raw: String,
    /// LaTeX body between the display delimiters.
    pub(crate) body: String,
}

/// Result of rendering a LaTeX expression into an SVG cache file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LatexSvgRender {
    /// Path to the SVG file consumed by GPUI's image element.
    pub(crate) path: PathBuf,
    /// SVG document content, used by export paths.
    pub(crate) svg: String,
}

impl LatexSvgRender {
    /// Width and height of the formula in pixels, from the SVG's viewBox.
    /// `None` unless both are finite and positive (a broken viewBox must
    /// not size an element at NaN or zero).
    pub(crate) fn size(&self) -> Option<(f32, f32)> {
        let start = self.svg.find("viewBox=\"")? + "viewBox=\"".len();
        let end = start + self.svg[start..].find('"')?;
        // Numbers are separated by whitespace and/or commas.
        let mut numbers = self.svg[start..end]
            .split(|ch: char| ch.is_whitespace() || ch == ',')
            .filter(|value| !value.is_empty())
            .map(|value| value.parse::<f32>().ok());
        // Skip min-x and min-y.
        numbers.next()??;
        numbers.next()??;
        let (width, height) = (numbers.next()??, numbers.next()??);
        (width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0)
            .then_some((width, height))
    }
}

/// Parse a raw `$$...$$` Markdown block into the LaTeX body it contains.
pub(crate) fn parse_display_math_source(raw: &str) -> Option<DisplayMathSource> {
    let raw = raw.trim_matches('\n').to_string();
    let lines = raw.split('\n').collect::<Vec<_>>();
    if lines.is_empty() {
        return None;
    }

    if lines.len() == 1 {
        let line = strip_display_indent(lines[0])?.trim_end();
        let body_and_close = line.strip_prefix("$$")?;
        let close = body_and_close.find("$$")?;
        let body = body_and_close[..close].trim().to_string();
        return Some(DisplayMathSource { raw, body });
    }

    let opener = strip_display_indent(lines[0])?.trim_end();
    let closer = lines.last()?.trim();
    if opener != "$$" || closer != "$$" {
        return None;
    }

    let body = lines[1..lines.len() - 1].join("\n");
    Some(DisplayMathSource { raw, body })
}

/// Display font size used for rendered display-math blocks.
pub(crate) fn display_math_font_size(base_font_size: f32) -> f32 {
    base_font_size * DISPLAY_MATH_SCALE
}

/// Display font size used for rendered inline math.
pub(crate) fn inline_math_font_size(base_font_size: f32) -> f32 {
    base_font_size * INLINE_MATH_SCALE
}

/// How a formula is set: on its own line, or within a line of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MathMode {
    /// `$$…$$`: display style (limits above and below, full-size fractions).
    Display,
    /// `$…$`: text style, as TeX and KaTeX set inline math (limits beside
    /// the operator, smaller fractions), with little padding.
    Inline,
}

/// Render a display-math source into a cached SVG file.
pub(crate) fn render_display_math_svg(
    source: &DisplayMathSource,
    text_color: Hsla,
    font_size: f32,
) -> anyhow::Result<LatexSvgRender> {
    render_latex_svg_to_cache(&source.body, text_color, font_size, MathMode::Display)
}

/// Render an inline LaTeX body into a cached SVG file.
pub(crate) fn render_inline_math_svg(
    latex: &str,
    text_color: Hsla,
    font_size: f32,
) -> anyhow::Result<LatexSvgRender> {
    render_latex_svg_to_cache(latex, text_color, font_size, MathMode::Inline)
}

/// Renders a formula and retains its SVG at a parameter-derived cache path.
fn render_latex_svg_to_cache(
    latex: &str,
    text_color: Hsla,
    font_size: f32,
    mode: MathMode,
) -> anyhow::Result<LatexSvgRender> {
    let key = latex_cache_key(latex, text_color, font_size, mode);
    // In memory first (the editor asks again on every frame), then the
    // disk cache; only a formula found in neither is typeset.
    static RENDERED: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, LatexSvgRender>>,
    > = std::sync::OnceLock::new();
    let rendered = RENDERED.get_or_init(Default::default);
    // The disk file may have been pruned since; then it is written again.
    if let Some(hit) = rendered
        .lock()
        .ok()
        .and_then(|map| map.get(&key).cloned())
        .filter(|hit| hit.path.exists())
    {
        return Ok(hit);
    }
    let path = latex_cache_dir()?.join(format!("{key}.svg"));
    let svg = match fs::read_to_string(&path) {
        Ok(svg) if !svg.is_empty() => {
            mark_svg_cache_hit(&path);
            svg
        }
        _ => {
            let svg = render_latex_to_svg(latex, text_color, font_size, mode)?;
            fs::write(&path, &svg)
                .with_context(|| format!("failed to write LaTeX SVG cache '{}'", path.display()))?;
            svg
        }
    };
    let result = LatexSvgRender { path, svg };
    if let Ok(mut map) = rendered.lock() {
        // A bound on memory for documents with very many formulas.
        if map.len() >= 2048 {
            map.clear();
        }
        map.insert(key, result.clone());
    }
    Ok(result)
}

/// Render a LaTeX expression into self-contained SVG text.
pub(crate) fn render_latex_to_svg(
    latex: &str,
    text_color: Hsla,
    font_size: f32,
    mode: MathMode,
) -> anyhow::Result<String> {
    let parsed = ratex_parser::parse(latex).map_err(|err| anyhow!("{err}"))?;
    let (style, padding) = match mode {
        MathMode::Display => (
            ratex_types::math_style::MathStyle::Display,
            (font_size * 0.35).max(4.0),
        ),
        MathMode::Inline => (
            ratex_types::math_style::MathStyle::Text,
            (font_size * 0.08).max(1.0),
        ),
    };
    let options = ratex_layout::LayoutOptions {
        style,
        ..ratex_layout::LayoutOptions::default()
    };
    let layout = ratex_layout::layout(&parsed, &options);
    let display_list = ratex_layout::to_display_list(&layout);
    let mut svg = ratex_svg::render_to_svg(
        &display_list,
        &ratex_svg::SvgOptions {
            font_size: f64::from(font_size.max(1.0)),
            padding: f64::from(padding),
            embed_glyphs: true,
            ..ratex_svg::SvgOptions::default()
        },
    );
    svg = recolor_default_black(&svg, &svg_color(text_color));
    Ok(svg)
}

/// Stable cache key for formula content and visual parameters.
pub(crate) fn latex_cache_key(
    latex: &str,
    text_color: Hsla,
    font_size: f32,
    mode: MathMode,
) -> String {
    let mut hasher = DefaultHasher::new();
    latex.hash(&mut hasher);
    mode.hash(&mut hasher);
    svg_color(text_color).hash(&mut hasher);
    font_size.to_bits().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Removes up to three leading spaces from a display-math delimiter line.
fn strip_display_indent(line: &str) -> Option<&str> {
    let indent = line.bytes().take_while(|byte| *byte == b' ').count();
    (indent <= 3).then_some(&line[indent..])
}

/// Creates the per-user LaTeX SVG cache, falling back to the temp directory.
fn latex_cache_dir() -> anyhow::Result<PathBuf> {
    let dir = velin_cache_root().join("latex-svg");
    fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create LaTeX SVG cache '{}'", dir.display()))?;
    Ok(dir)
}

/// Formats a GPUI color for replacement in RaTeX's SVG output.
fn svg_color(color: Hsla) -> String {
    let color = Rgba::from(color);
    format!(
        "rgba({},{},{},{})",
        color_channel(color.r),
        color_channel(color.g),
        color_channel(color.b),
        trim_float(f64::from(color.a.clamp(0.0, 1.0)))
    )
}

/// Clamps and rounds a normalized color component to an 8-bit channel.
fn color_channel(channel: f32) -> u8 {
    (channel.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Formats opacity to three decimals without trailing zeroes.
fn trim_float(value: f64) -> String {
    let formatted = format!("{value:.3}");
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

/// Replaces RaTeX's default black fill with the theme text color.
fn recolor_default_black(svg: &str, color: &str) -> String {
    svg.replace("rgba(0,0,0,1)", color)
        .replace("rgba(0, 0, 0, 1)", color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::rgba;

    #[test]
    fn parses_single_line_display_math() {
        let parsed = parse_display_math_source("$$x^2$$").expect("display math");
        assert_eq!(parsed.body, "x^2");
        assert_eq!(parsed.raw, "$$x^2$$");
    }

    #[test]
    fn parses_multiline_display_math() {
        let parsed = parse_display_math_source("$$\n\\int_0^1 x^2 dx\n$$").expect("display math");
        assert_eq!(parsed.body, "\\int_0^1 x^2 dx");
    }

    #[test]
    fn rejects_unclosed_display_math() {
        assert!(parse_display_math_source("$$\n\\frac{1}{2}").is_none());
    }

    #[test]
    fn cache_key_changes_with_theme_inputs() {
        let first = latex_cache_key(
            "\\frac{1}{2}",
            Hsla::from(rgba(0xffffffff)),
            18.0,
            MathMode::Display,
        );
        let second = latex_cache_key(
            "\\frac{1}{2}",
            Hsla::from(rgba(0x000000ff)),
            18.0,
            MathMode::Display,
        );
        assert_ne!(first, second);
    }

    #[test]
    fn svg_size_needs_a_finite_positive_view_box() {
        let size = |view_box: &str| {
            LatexSvgRender {
                path: PathBuf::new(),
                svg: format!("<svg viewBox=\"{view_box}\"></svg>"),
            }
            .size()
        };
        assert_eq!(size("0 0 20 10"), Some((20.0, 10.0)));
        assert_eq!(size("0,0,20,10"), Some((20.0, 10.0)));
        assert_eq!(size("0, 0, 20, 10"), Some((20.0, 10.0)));
        assert_eq!(size("0 0 0 10"), None);
        assert_eq!(size("0 0 -5 10"), None);
        assert_eq!(size("0 0 NaN 10"), None);
        assert_eq!(size("0 0 inf 10"), None);
        assert_eq!(size("0 0 20"), None);
    }

    #[test]
    fn cached_formulas_are_not_typeset_again() {
        let color = rgba(0x112233ff).into();
        let latex = format!("x_{{{}}}", uuid::Uuid::new_v4().simple());
        // A file already in the disk cache is used as it is, without
        // typesetting: plant one and get exactly it back.
        let key = latex_cache_key(&latex, color, 17.0, MathMode::Inline);
        let path = latex_cache_dir().unwrap().join(format!("{key}.svg"));
        let planted = "<svg viewBox=\"0 0 3 4\"></svg>";
        fs::write(&path, planted).unwrap();
        let first = render_inline_math_svg(&latex, color, 17.0).unwrap();
        assert_eq!(first.svg, planted);
        assert_eq!(first.size(), Some((3.0, 4.0)));
        // From memory the second time.
        assert_eq!(render_inline_math_svg(&latex, color, 17.0).unwrap(), first);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn display_math_font_size_scales_base_text_size() {
        assert_eq!(display_math_font_size(20.0), 25.0);
    }

    #[test]
    fn inline_math_font_size_scales_base_text_size() {
        assert!((inline_math_font_size(20.0) - 22.4).abs() < 0.001);
    }

    #[test]
    fn renders_basic_formula_svg() {
        let svg = render_latex_to_svg(
            "\\frac{1}{2}",
            Hsla::from(rgba(0xffffffff)),
            18.0,
            MathMode::Display,
        )
        .expect("svg");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
    }

    #[test]
    fn invalid_latex_returns_error() {
        assert!(
            render_latex_to_svg(
                "\\frac{a}",
                Hsla::from(rgba(0xffffffff)),
                18.0,
                MathMode::Display
            )
            .is_err()
        );
    }

    #[test]
    fn inline_math_is_set_in_text_style() {
        let color = Hsla::from(rgba(0xffffffff));
        let sum = "\\sum_{i=1}^{n} i = \\frac{n(n+1)}{2}";
        let size = |mode| {
            let svg = render_latex_to_svg(sum, color, 18.0, mode).expect("svg");
            LatexSvgRender {
                path: PathBuf::new(),
                svg,
            }
            .size()
            .expect("viewBox")
        };
        let (_, display_height) = size(MathMode::Display);
        let (_, inline_height) = size(MathMode::Inline);
        // Limits beside the sum and a text-size fraction: much flatter, so
        // the formula fits a line of text without being shrunk.
        assert!(
            inline_height < display_height * 0.7,
            "{inline_height} vs {display_height}"
        );
    }
}
