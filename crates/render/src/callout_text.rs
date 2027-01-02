use resvg::{tiny_skia, usvg};
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq)]
pub struct CalloutTextPlacement {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub font_size_px: f32,
    pub color_hex: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShortcutCapBadge {
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub font_size_px: f32,
    pub opacity: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionBurnInStyle {
    Minimal,
    HighlightWord,
    Boxed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CaptionBurnInFrame {
    pub words: Vec<String>,
    pub active_word_index: Option<usize>,
    pub x: f32,
    pub y: f32,
    pub max_width: f32,
    pub font_size_px: f32,
    pub style: CaptionBurnInStyle,
}

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
}

pub fn callout_placements_hash(
    out_w: u32,
    out_h: u32,
    content_rect: [f32; 4],
    placements: &[CalloutTextPlacement],
) -> u64 {
    full_overlay_hash(out_w, out_h, content_rect, placements, &[], None)
}

pub fn overlay_hud_hash(
    out_w: u32,
    out_h: u32,
    content_rect: [f32; 4],
    placements: &[CalloutTextPlacement],
    badges: &[ShortcutCapBadge],
) -> u64 {
    full_overlay_hash(out_w, out_h, content_rect, placements, badges, None)
}

pub fn full_overlay_hash(
    out_w: u32,
    out_h: u32,
    content_rect: [f32; 4],
    placements: &[CalloutTextPlacement],
    badges: &[ShortcutCapBadge],
    caption: Option<&CaptionBurnInFrame>,
) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    fnv1a_update(&mut h, &out_w.to_le_bytes());
    fnv1a_update(&mut h, &out_h.to_le_bytes());
    for v in content_rect {
        fnv1a_update(&mut h, &v.to_bits().to_le_bytes());
    }
    fnv1a_update(&mut h, &(placements.len() as u32).to_le_bytes());
    for p in placements {
        for v in [p.x, p.y, p.width, p.height, p.font_size_px] {
            fnv1a_update(&mut h, &v.to_bits().to_le_bytes());
        }
        fnv1a_update(&mut h, p.color_hex.as_bytes());
        fnv1a_update(&mut h, &[0xFF]);
        fnv1a_update(&mut h, p.text.as_bytes());
        fnv1a_update(&mut h, &[0xFE]);
    }
    fnv1a_update(&mut h, &(badges.len() as u32).to_le_bytes());
    for b in badges {
        for v in [b.x, b.y, b.font_size_px, b.opacity] {
            fnv1a_update(&mut h, &v.to_bits().to_le_bytes());
        }
        fnv1a_update(&mut h, b.label.as_bytes());
        fnv1a_update(&mut h, &[0xFD]);
    }
    match caption {
        None => fnv1a_update(&mut h, &[0]),
        Some(cap) => {
            fnv1a_update(&mut h, &[1]);
            let style_tag = match cap.style {
                CaptionBurnInStyle::Minimal => 0u8,
                CaptionBurnInStyle::HighlightWord => 1u8,
                CaptionBurnInStyle::Boxed => 2u8,
            };
            fnv1a_update(&mut h, &[style_tag]);
            for v in [cap.x, cap.y, cap.max_width, cap.font_size_px] {
                fnv1a_update(&mut h, &v.to_bits().to_le_bytes());
            }
            let active_tag = cap.active_word_index.map_or(u32::MAX, |i| i as u32);
            fnv1a_update(&mut h, &active_tag.to_le_bytes());
            fnv1a_update(&mut h, &(cap.words.len() as u32).to_le_bytes());
            for word in &cap.words {
                fnv1a_update(&mut h, word.as_bytes());
                fnv1a_update(&mut h, &[0xFC]);
            }
        }
    }
    h
}

/// Normalized 0..10 x 0..12 single-stroke glyph path segments for printable ASCII.
fn stroke_glyph_path(ch: char) -> &'static str {
    match ch.to_ascii_uppercase() {
        'A' => "M1,12 L5,1 L9,12 M2.6,8 L7.4,8",
        'B' => "M1.5,1 L1.5,12 M1.5,1 L6.5,1 C8.5,1 8.5,6.2 6.5,6.2 L1.5,6.2 M1.5,6.2 L7,6.2 C9.2,6.2 9.2,12 7,12 L1.5,12",
        'C' => "M8.8,3 C7.8,1.5 6.4,1 4.8,1 C2.2,1 1,3.3 1,6.5 C1,9.7 2.2,12 4.8,12 C6.4,12 7.8,11.5 8.8,10",
        'D' => "M1.5,1 L1.5,12 L5.2,12 C8,12 9,9.6 9,6.5 C9,3.4 8,1 5.2,1 Z",
        'E' => "M8.5,1 L1.5,1 L1.5,12 L8.5,12 M1.5,6.4 L7.2,6.4",
        'F' => "M8.5,1 L1.5,1 L1.5,12 M1.5,6.4 L7.2,6.4",
        'G' => "M8.8,3 C7.8,1.5 6.4,1 4.8,1 C2.2,1 1,3.3 1,6.5 C1,9.7 2.2,12 4.8,12 C7.3,12 8.8,10.2 8.8,7.4 L5.4,7.4",
        'H' => "M1.5,1 L1.5,12 M8.5,1 L8.5,12 M1.5,6.4 L8.5,6.4",
        'I' => "M2.5,1 L7.5,1 M5,1 L5,12 M2.5,12 L7.5,12",
        'J' => "M7.8,1 L7.8,8.8 C7.8,11 6.3,12 4.5,12 C2.8,12 1.6,10.9 1.5,9.4",
        'K' => "M1.5,1 L1.5,12 M8.5,1 L1.5,7.2 M4.1,5 L8.8,12",
        'L' => "M1.8,1 L1.8,12 L8.6,12",
        'M' => "M1,12 L1,1 L5,7.2 L9,1 L9,12",
        'N' => "M1.5,12 L1.5,1 L8.5,12 L8.5,1",
        'O' => "M5,1 C2.2,1 1,3.3 1,6.5 C1,9.7 2.2,12 5,12 C7.8,12 9,9.7 9,6.5 C9,3.3 7.8,1 5,1 Z",
        'P' => "M1.5,12 L1.5,1 L6.4,1 C8.5,1 9,2.4 9,4 C9,5.6 8.5,7 6.4,7 L1.5,7",
        'Q' => "M5,1 C2.2,1 1,3.3 1,6.5 C1,9.7 2.2,12 5,12 C7.8,12 9,9.7 9,6.5 C9,3.3 7.8,1 5,1 Z M6,9.2 L9.2,12.4",
        'R' => "M1.5,12 L1.5,1 L6.4,1 C8.5,1 9,2.4 9,4 C9,5.6 8.5,6.8 6.4,6.8 L1.5,6.8 M5.6,6.8 L8.9,12",
        'S' => "M8.6,2.8 C7.8,1.5 6.4,1 4.8,1 C2.5,1 1.3,2.2 1.3,3.7 C1.3,5.3 2.5,6.1 5,6.5 C7.6,6.9 8.9,7.7 8.9,9.4 C8.9,11 7.4,12 5,12 C3.1,12 1.7,11.3 1.1,9.9",
        'T' => "M1,1 L9,1 M5,1 L5,12",
        'U' => "M1.5,1 L1.5,8.4 C1.5,10.7 3,12 5,12 C7,12 8.5,10.7 8.5,8.4 L8.5,1",
        'V' => "M1,1 L5,12 L9,1",
        'W' => "M0.8,1 L2.7,12 L5,5.8 L7.3,12 L9.2,1",
        'X' => "M1.2,1 L8.8,12 M8.8,1 L1.2,12",
        'Y' => "M1.2,1 L5,6.6 L8.8,1 M5,6.6 L5,12",
        'Z' => "M1.2,1 L8.8,1 L1.2,12 L8.8,12",
        '0' => "M5,1 C2.4,1 1.2,3.2 1.2,6.5 C1.2,9.8 2.4,12 5,12 C7.6,12 8.8,9.8 8.8,6.5 C8.8,3.2 7.6,1 5,1 Z M2.4,9.8 L7.6,3.2",
        '1' => "M2.8,3 L5.2,1 L5.2,12 M2.6,12 L7.8,12",
        '2' => "M1.5,3.5 C1.8,1.8 3.2,1 5,1 C7.1,1 8.5,2.2 8.5,3.9 C8.5,5.7 7.1,7 1.4,12 L8.7,12",
        '3' => "M1.6,2.8 C2.4,1.5 3.6,1 5,1 C7.1,1 8.5,2.1 8.5,3.8 C8.5,5.2 7.5,6.2 5.4,6.3 C7.6,6.4 8.8,7.6 8.8,9.3 C8.8,11 7.2,12 5,12 C3.3,12 2.1,11.3 1.4,10",
        '4' => "M7.2,12 L7.2,1 L1.2,8.4 L9,8.4",
        '5' => "M8.3,1 L2.1,1 L1.6,6 C2.5,5.3 3.7,5 5.1,5 C7.3,5 8.7,6.3 8.7,8.5 C8.7,10.7 7.2,12 4.8,12 C3.1,12 1.8,11.2 1.2,9.9",
        '6' => "M8.2,2.5 C7.4,1.4 6.2,1 5,1 C2.6,1 1.3,3.3 1.3,6.7 C1.3,10.1 2.7,12 5.1,12 C7.3,12 8.7,10.5 8.7,8.4 C8.7,6.4 7.3,5 5.1,5 C3.4,5 2.1,5.9 1.4,7.3",
        '7' => "M1.2,1 L8.8,1 L3.8,12",
        '8' => "M5,6.2 C2.8,6.2 1.6,5 1.6,3.6 C1.6,2 3,1 5,1 C7,1 8.4,2 8.4,3.6 C8.4,5 7.2,6.2 5,6.2 Z M5,6.2 C2.6,6.2 1.2,7.5 1.2,9.2 C1.2,10.9 2.8,12 5,12 C7.2,12 8.8,10.9 8.8,9.2 C8.8,7.5 7.4,6.2 5,6.2 Z",
        '9' => "M8.6,5.8 C7.9,7.1 6.6,7.9 4.9,7.9 C2.7,7.9 1.3,6.5 1.3,4.5 C1.3,2.4 2.8,1 5,1 C7.5,1 8.8,3 8.8,6.4 C8.8,9.8 7.3,12 4.9,12 C3.6,12 2.4,11.5 1.7,10.5",
        '.' => "M5,11.4 L5,11.8",
        ',' => "M5.2,10.6 L4.1,13",
        ':' => "M5,4.2 L5,4.6 M5,9.6 L5,10",
        ';' => "M5,4.2 L5,4.6 M5.2,9.8 L4.1,12.2",
        '!' => "M5,1 L5,8.4 M5,11.2 L5,11.6",
        '?' => "M1.7,3.6 C1.9,1.9 3.2,1 5,1 C7,1 8.4,2.1 8.4,3.7 C8.4,5.4 6.9,6.2 5.4,7 L5,8.5 M5,11.2 L5,11.6",
        '-' => "M2,6.5 L8,6.5",
        '_' => "M1,12 L9,12",
        '+' => "M5,3.4 L5,9.6 M1.9,6.5 L8.1,6.5",
        '=' => "M1.8,4.8 L8.2,4.8 M1.8,8.2 L8.2,8.2",
        '/' => "M1.8,12 L8.2,1",
        '\\' => "M1.8,1 L8.2,12",
        '(' => "M6.8,1 C4.4,2.7 3.4,4.7 3.4,6.5 C3.4,8.3 4.4,10.3 6.8,12",
        ')' => "M3.2,1 C5.6,2.7 6.6,4.7 6.6,6.5 C6.6,8.3 5.6,10.3 3.2,12",
        '[' => "M7,1 L3.6,1 L3.6,12 L7,12",
        ']' => "M3,1 L6.4,1 L6.4,12 L3,12",
        '\'' => "M5,1 L4.4,4.5",
        '"' => "M3.6,1 L3.2,4.4 M6.4,1 L6,4.4",
        '#' => "M3.2,1 L2.1,12 M7.6,1 L6.5,12 M1.2,4.6 L8.8,4.6 M0.8,8.4 L8.4,8.4",
        '%' => "M1.8,11.5 L8.2,1.5 M2.8,3 A1.2,1.2 0 1,0 2.8,3.01 M7.2,10 A1.2,1.2 0 1,0 7.2,10.01",
        '&' => "M8.6,12 L2.6,5.2 C1.7,4.1 1.7,2.4 2.8,1.5 C3.9,0.7 5.6,1 6.2,2.2 C6.9,3.5 6.1,5 4.2,6.2 C2,7.5 1.1,9 1.6,10.4 C2.2,12 4.3,12.4 6.1,11.1 L8.5,8.6",
        '*' => "M5,2.5 L5,8.5 M2.2,4 L7.8,7 M7.8,4 L2.2,7",
        '>' => "M2.2,2 L7.8,6.5 L2.2,11",
        '<' => "M7.8,2 L2.2,6.5 L7.8,11",
        '|' => "M5,1 L5,12",
        '^' => "M2,5.6 L5,1.8 L8,5.6",
        '~' => "M1.2,6.6 C2.6,4.4 4.2,4.4 5,6.5 C5.8,8.6 7.4,8.6 8.8,6.4",
        '@' => "M6.8,8.4 C6.2,9.2 5.4,9.5 4.5,9.5 C3.2,9.5 2.4,8.4 2.6,6.8 C2.8,5.2 3.9,4.2 5.2,4.2 C6.5,4.2 7.2,5.2 7,6.8 L6.8,8.4 C6.7,9.4 7.8,9.8 8.6,8.8 C9.4,7.5 9.6,5.2 8.9,3.4 C8,1.4 5.9,0.8 4,1.2 C1.8,1.7 0.7,4.1 0.8,6.7 C0.9,9.6 2.8,12 5.8,12 C7,12 8.1,11.6 8.9,10.9",
        '$' => "M5,0.4 L5,12.6 M8,3 C7.2,1.9 6.1,1.4 4.9,1.4 C3,1.4 1.8,2.5 1.8,3.9 C1.8,5.4 3,6.1 5,6.5 C7,6.9 8.2,7.6 8.2,9.2 C8.2,10.6 6.9,11.6 5,11.6 C3.4,11.6 2.2,10.9 1.6,9.8",
        '{' => "M6.8,1 C5.2,1 4.6,1.8 4.6,3.2 L4.6,4.9 C4.6,5.8 4,6.4 3,6.5 C4,6.6 4.6,7.2 4.6,8.1 L4.6,9.8 C4.6,11.2 5.2,12 6.8,12",
        '}' => "M3.2,1 C4.8,1 5.4,1.8 5.4,3.2 L5.4,4.9 C5.4,5.8 6,6.4 7,6.5 C6,6.6 5.4,7.2 5.4,8.1 L5.4,9.8 C5.4,11.2 4.8,12 3.2,12",
        '`' => "M4,1 L6,3.4",
        ' ' => "",
        _ => "M2,2 L8,2 L8,11 L2,11 Z",
    }
}

fn wrap_text_lines(text: &str, max_chars: usize) -> Vec<String> {
    let limit = max_chars.max(4);
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let trimmed = para.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut cur = String::new();
        for word in trimmed.split_whitespace() {
            if cur.is_empty() {
                if word.len() <= limit {
                    cur.push_str(word);
                } else {
                    let mut rest = word;
                    while rest.len() > limit {
                        lines.push(rest[..limit].to_string());
                        rest = &rest[limit..];
                    }
                    cur.push_str(rest);
                }
            } else if cur.len() + 1 + word.len() <= limit {
                cur.push(' ');
                cur.push_str(word);
            } else {
                lines.push(std::mem::take(&mut cur));
                cur.push_str(word);
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    lines
}

fn sanitize_hex_color(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('#')
        && (trimmed.len() == 4 || trimmed.len() == 7)
        && trimmed[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        trimmed.to_string()
    } else {
        "#FFFFFF".to_string()
    }
}

/// Rasterizes callout annotation text into a premultiplied RGBA8 buffer of `out_w * out_h`.
pub fn rasterize_callout_overlay(
    out_w: u32,
    out_h: u32,
    content_rect: [f32; 4],
    placements: &[CalloutTextPlacement],
) -> Result<Vec<u8>, String> {
    rasterize_overlay_with_hud(out_w, out_h, content_rect, placements, &[])
}

/// Rasterizes callout text and modifier-only shortcut cap HUD badges into a premultiplied RGBA8 buffer.
pub fn rasterize_overlay_with_hud(
    out_w: u32,
    out_h: u32,
    content_rect: [f32; 4],
    placements: &[CalloutTextPlacement],
    badges: &[ShortcutCapBadge],
) -> Result<Vec<u8>, String> {
    rasterize_full_overlay(out_w, out_h, content_rect, placements, badges, None)
}

/// Rasterizes callout text, shortcut cap badges, and optional burn-in captions into a premultiplied RGBA8 buffer.
pub fn rasterize_full_overlay(
    out_w: u32,
    out_h: u32,
    content_rect: [f32; 4],
    placements: &[CalloutTextPlacement],
    badges: &[ShortcutCapBadge],
    caption: Option<&CaptionBurnInFrame>,
) -> Result<Vec<u8>, String> {
    let w = out_w.max(1);
    let h = out_h.max(1);
    let expected_len = (w as usize) * (h as usize) * 4;
    let active: Vec<&CalloutTextPlacement> = placements
        .iter()
        .filter(|p| !p.text.trim().is_empty() && p.width > 4.0 && p.height > 4.0)
        .collect();
    let active_badges: Vec<&ShortcutCapBadge> = badges
        .iter()
        .filter(|b| !b.label.trim().is_empty() && b.opacity > 0.01)
        .collect();
    let active_caption = caption.filter(|c| c.words.iter().any(|word| !word.trim().is_empty()));
    if active.is_empty() && active_badges.is_empty() && active_caption.is_none() {
        return Ok(vec![0u8; expected_len]);
    }

    let mut svg = String::with_capacity(2048);
    let _ = writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#
    );
    if !active.is_empty() {
        let _ = writeln!(
            svg,
            r#"<defs><clipPath id="c"><rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}"/></clipPath></defs>"#,
            content_rect[0],
            content_rect[1],
            content_rect[2].max(0.0),
            content_rect[3].max(0.0)
        );
        svg.push_str(r#"<g clip-path="url(#c)">"#);

        for p in active {
            let pad_x = 12.0f32.min(p.width * 0.14);
            let pad_y = 8.0f32.min(p.height * 0.14);
            let inner_w = (p.width - pad_x * 2.0).max(8.0);
            let inner_h = (p.height - pad_y * 2.0).max(8.0);
            let font_px = p.font_size_px.clamp(10.0, 54.0);
            let glyph_scale = font_px / 12.0;
            let advance_x = 10.0 * glyph_scale * 0.86;
            let line_h = font_px * 1.28;
            let max_chars = (inner_w / advance_x.max(1.0)).floor() as usize;
            let lines = wrap_text_lines(&p.text, max_chars);
            let max_lines = ((inner_h / line_h).floor() as usize).max(1);
            let shown: Vec<&String> = lines.iter().take(max_lines).collect();
            if shown.is_empty() {
                continue;
            }
            let block_h = shown.len() as f32 * line_h - (line_h - font_px);
            let start_y = p.y + (p.height - block_h) * 0.5;
            let stroke_w = (font_px * 0.115).max(1.35);
            let color = sanitize_hex_color(&p.color_hex);

            for (li, line) in shown.iter().enumerate() {
                let line_w = line.chars().count() as f32 * advance_x;
                let start_x = p.x + (p.width - line_w) * 0.5;
                let ly = start_y + li as f32 * line_h;
                for (ci, ch) in line.chars().enumerate() {
                    let d = stroke_glyph_path(ch);
                    if d.is_empty() {
                        continue;
                    }
                    let gx = start_x + ci as f32 * advance_x;
                    let _ = writeln!(
                        svg,
                        r#"<path d="{d}" transform="translate({gx:.2},{ly:.2}) scale({glyph_scale:.4})" fill="none" stroke="{color}" stroke-width="{:.3}" stroke-linecap="round" stroke-linejoin="round"/>"#,
                        stroke_w / glyph_scale.max(1e-4)
                    );
                }
            }
        }
        svg.push_str("</g>");
    }

    for b in active_badges {
        let tokens: Vec<&str> = b
            .label
            .split('+')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if tokens.is_empty() {
            continue;
        }
        let op = b.opacity.clamp(0.0, 1.0);
        let font_px = b.font_size_px.clamp(12.0, 36.0);
        let glyph_scale = font_px / 12.0;
        let advance_x = 10.0 * glyph_scale * 0.86;
        let key_pad_x = font_px * 0.62;
        let key_h = font_px * 1.9;
        let key_gap = font_px * 0.45;
        let cap_pad_x = font_px * 0.5;
        let cap_pad_y = font_px * 0.35;
        let stroke_w = (font_px * 0.115).max(1.35);

        let key_widths: Vec<f32> = tokens
            .iter()
            .map(|t| (t.chars().count() as f32 * advance_x + key_pad_x * 2.0).max(key_h))
            .collect();
        let keys_total_w: f32 =
            key_widths.iter().sum::<f32>() + key_gap * (tokens.len().saturating_sub(1) as f32);
        let cap_w = keys_total_w + cap_pad_x * 2.0;
        let cap_h = key_h + cap_pad_y * 2.0;
        let cx = b.x.clamp(
            cap_w * 0.5 + 8.0,
            (w as f32 - cap_w * 0.5 - 8.0).max(cap_w * 0.5),
        );
        let cy = b.y.clamp(
            cap_h * 0.5 + 8.0,
            (h as f32 - cap_h * 0.5 - 8.0).max(cap_h * 0.5),
        );
        let cap_x = cx - cap_w * 0.5;
        let cap_y = cy - cap_h * 0.5;

        let _ = writeln!(svg, r#"<g opacity="{op:.3}">"#);
        let _ = writeln!(
            svg,
            r#"<rect x="{cap_x:.2}" y="{cap_y:.2}" width="{cap_w:.2}" height="{cap_h:.2}" rx="{:.2}" fill="rgb(17,18,20)" fill-opacity="0.90" stroke="rgb(255,255,255)" stroke-opacity="0.32" stroke-width="1.2"/>"#,
            cap_h * 0.28
        );

        let mut cur_x = cap_x + cap_pad_x;
        let key_y = cap_y + cap_pad_y;
        let text_y = key_y + (key_h - font_px) * 0.5;
        for (i, tok) in tokens.iter().enumerate() {
            let kw = key_widths[i];
            let _ = writeln!(
                svg,
                r#"<rect x="{cur_x:.2}" y="{key_y:.2}" width="{kw:.2}" height="{key_h:.2}" rx="{:.2}" fill="rgb(32,33,38)" stroke="rgb(255,255,255)" stroke-opacity="0.68" stroke-width="1.2"/>"#,
                key_h * 0.22
            );
            let text_w = tok.chars().count() as f32 * advance_x;
            let start_x = cur_x + (kw - text_w) * 0.5;
            for (ci, ch) in tok.chars().enumerate() {
                let d = stroke_glyph_path(ch);
                if d.is_empty() {
                    continue;
                }
                let gx = start_x + ci as f32 * advance_x;
                let _ = writeln!(
                    svg,
                    r#"<path d="{d}" transform="translate({gx:.2},{text_y:.2}) scale({glyph_scale:.4})" fill="none" stroke="rgb(255,255,255)" stroke-width="{:.3}" stroke-linecap="round" stroke-linejoin="round"/>"#,
                    stroke_w / glyph_scale.max(1e-4)
                );
            }
            cur_x += kw + key_gap;
        }
        svg.push_str("</g>");
    }

    if let Some(cap) = active_caption {
        append_caption_svg(&mut svg, cap, w as f32, h as f32);
    }

    svg.push_str("</svg>");

    let opts = usvg::Options::default();
    let tree =
        usvg::Tree::from_str(&svg, &opts).map_err(|e| format!("callout SVG parse failed: {e}"))?;
    let mut pixmap = tiny_skia::Pixmap::new(w, h)
        .ok_or_else(|| format!("failed to allocate {w}x{h} callout overlay pixmap"))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    Ok(pixmap.take())
}

fn append_caption_svg(svg: &mut String, cap: &CaptionBurnInFrame, canvas_w: f32, canvas_h: f32) {
    let font_px = cap.font_size_px.clamp(12.0, 54.0);
    let glyph_scale = font_px / 12.0;
    let advance_x = 10.0 * glyph_scale * 0.86;
    let word_gap = (advance_x * 0.72).max(font_px * 0.32);
    let pill_pad_x = font_px * 0.28;
    let pill_pad_y = font_px * 0.16;
    let line_h = font_px * 1.48;
    let pad_x = font_px * 0.82;
    let pad_y = font_px * 0.48;
    let stroke_w = (font_px * 0.12).max(1.5);
    let max_line_w = (cap.max_width - pad_x * 2.0).clamp(80.0, (canvas_w - 32.0).max(80.0));

    let mut lines: Vec<Vec<(usize, &str, f32)>> = Vec::new();
    let mut cur_line: Vec<(usize, &str, f32)> = Vec::new();
    let mut cur_w = 0.0f32;
    for (idx, raw) in cap.words.iter().enumerate() {
        let word = raw.trim();
        if word.is_empty() {
            continue;
        }
        let ww = word.chars().count() as f32 * advance_x;
        let extra = if cur_line.is_empty() {
            ww
        } else {
            word_gap + ww
        };
        if !cur_line.is_empty() && cur_w + extra > max_line_w {
            lines.push(std::mem::take(&mut cur_line));
            cur_w = 0.0;
        }
        let step = if cur_line.is_empty() {
            ww
        } else {
            word_gap + ww
        };
        cur_line.push((idx, word, ww));
        cur_w += step;
    }
    if !cur_line.is_empty() {
        lines.push(cur_line);
    }
    if lines.is_empty() {
        return;
    }

    let line_widths: Vec<f32> = lines
        .iter()
        .map(|line| {
            line.iter().map(|(_, _, ww)| *ww).sum::<f32>()
                + word_gap * (line.len().saturating_sub(1) as f32)
        })
        .collect();
    let block_inner_w = line_widths.iter().copied().fold(0.0f32, f32::max);
    let block_inner_h = lines.len() as f32 * line_h - (line_h - font_px);
    let box_w = block_inner_w + pad_x * 2.0;
    let box_h = block_inner_h + pad_y * 2.0;
    let cx = cap.x.clamp(
        box_w * 0.5 + 12.0,
        (canvas_w - box_w * 0.5 - 12.0).max(box_w * 0.5),
    );
    let cy = cap.y.clamp(
        box_h * 0.5 + 12.0,
        (canvas_h - box_h * 0.5 - 12.0).max(box_h * 0.5),
    );
    let box_x = cx - box_w * 0.5;
    let box_y = cy - box_h * 0.5;

    match cap.style {
        CaptionBurnInStyle::Minimal => {
            let _ = writeln!(
                svg,
                r#"<rect x="{box_x:.2}" y="{box_y:.2}" width="{box_w:.2}" height="{box_h:.2}" rx="{:.2}" fill="rgb(17,18,20)" fill-opacity="0.78"/>"#,
                font_px * 0.42
            );
        }
        CaptionBurnInStyle::HighlightWord => {
            let _ = writeln!(
                svg,
                r#"<rect x="{box_x:.2}" y="{box_y:.2}" width="{box_w:.2}" height="{box_h:.2}" rx="{:.2}" fill="rgb(17,18,20)" fill-opacity="0.86" stroke="rgb(255,255,255)" stroke-opacity="0.24" stroke-width="1.2"/>"#,
                font_px * 0.42
            );
        }
        CaptionBurnInStyle::Boxed => {
            let _ = writeln!(
                svg,
                r#"<rect x="{box_x:.2}" y="{box_y:.2}" width="{box_w:.2}" height="{box_h:.2}" rx="{:.2}" fill="rgb(17,18,20)" fill-opacity="0.94" stroke="rgb(255,255,255)" stroke-opacity="0.92" stroke-width="1.8"/>"#,
                font_px * 0.24
            );
        }
    }

    for (li, line) in lines.iter().enumerate() {
        let lw = line_widths[li];
        let mut wx = cx - lw * 0.5;
        let wy = box_y + pad_y + li as f32 * line_h;
        for &(word_idx, word, ww) in line {
            let is_active = cap.active_word_index == Some(word_idx);
            let (glyph_color, glyph_opacity) = match cap.style {
                CaptionBurnInStyle::HighlightWord if is_active => {
                    let _ = writeln!(
                        svg,
                        r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{:.2}" fill="rgb(255,255,255)"/>"#,
                        wx - pill_pad_x,
                        wy - pill_pad_y,
                        ww + pill_pad_x * 2.0,
                        font_px + pill_pad_y * 2.0,
                        font_px * 0.22
                    );
                    ("rgb(17,18,20)", 1.0f32)
                }
                CaptionBurnInStyle::HighlightWord => ("rgb(255,255,255)", 0.80f32),
                CaptionBurnInStyle::Boxed if is_active => {
                    let _ = writeln!(
                        svg,
                        r#"<line x1="{wx:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="rgb(255,255,255)" stroke-width="2.2" stroke-linecap="round"/>"#,
                        wy + font_px + 3.0,
                        wx + ww,
                        wy + font_px + 3.0
                    );
                    ("rgb(255,255,255)", 1.0f32)
                }
                _ => ("rgb(255,255,255)", 0.96f32),
            };
            for (ci, ch) in word.chars().enumerate() {
                let d = stroke_glyph_path(ch);
                if d.is_empty() {
                    continue;
                }
                let gx = wx + ci as f32 * advance_x;
                let _ = writeln!(
                    svg,
                    r#"<path d="{d}" transform="translate({gx:.2},{wy:.2}) scale({glyph_scale:.4})" fill="none" stroke="{glyph_color}" stroke-opacity="{glyph_opacity:.2}" stroke-width="{:.3}" stroke-linecap="round" stroke-linejoin="round"/>"#,
                    stroke_w / glyph_scale.max(1e-4)
                );
            }
            wx += ww + word_gap;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_callout_overlay_returns_zeroed_buffer() {
        let buf = rasterize_callout_overlay(64, 32, [0.0, 0.0, 64.0, 32.0], &[])
            .expect("empty rasterize");
        assert_eq!(buf.len(), 64 * 32 * 4);
        assert!(buf.iter().all(|&b| b == 0));
    }

    #[test]
    fn callout_overlay_rasterizes_visible_glyphs_and_stable_hash() {
        let placements = vec![CalloutTextPlacement {
            x: 16.0,
            y: 16.0,
            width: 220.0,
            height: 64.0,
            font_size_px: 20.0,
            color_hex: "#FFFFFF".to_string(),
            text: "Look here!".to_string(),
        }];
        let h1 = callout_placements_hash(256, 96, [0.0, 0.0, 256.0, 96.0], &placements);
        let h2 = callout_placements_hash(256, 96, [0.0, 0.0, 256.0, 96.0], &placements);
        assert_eq!(h1, h2);

        let buf = rasterize_callout_overlay(256, 96, [0.0, 0.0, 256.0, 96.0], &placements)
            .expect("rasterize callout");
        let opaque = buf
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 64)
            .count();
        assert!(opaque > 40, "expected visible glyph pixels, got {opaque}");
    }

    #[test]
    fn shortcut_hud_badge_rasterizes_and_affects_hash() {
        let badges = vec![ShortcutCapBadge {
            label: "Ctrl+Shift+P".to_string(),
            x: 160.0,
            y: 48.0,
            font_size_px: 18.0,
            opacity: 1.0,
        }];
        let h_empty = overlay_hud_hash(320, 96, [0.0, 0.0, 320.0, 96.0], &[], &[]);
        let h_badge = overlay_hud_hash(320, 96, [0.0, 0.0, 320.0, 96.0], &[], &badges);
        assert_ne!(h_empty, h_badge);

        let buf = rasterize_overlay_with_hud(320, 96, [0.0, 0.0, 320.0, 96.0], &[], &badges)
            .expect("rasterize badge");
        let opaque = buf
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 64)
            .count();
        assert!(
            opaque > 200,
            "expected visible shortcut badge pixels, got {opaque}"
        );
    }

    #[test]
    fn caption_burn_in_rasterizes_all_styles_and_active_word_changes_hash() {
        let base_cap = CaptionBurnInFrame {
            words: vec![
                "Hello".to_string(),
                "Acuta".to_string(),
                "world".to_string(),
            ],
            active_word_index: Some(0),
            x: 240.0,
            y: 96.0,
            max_width: 420.0,
            font_size_px: 24.0,
            style: CaptionBurnInStyle::HighlightWord,
        };
        let mut shifted_cap = base_cap.clone();
        shifted_cap.active_word_index = Some(1);

        let h0 = full_overlay_hash(
            480,
            140,
            [0.0, 0.0, 480.0, 140.0],
            &[],
            &[],
            Some(&base_cap),
        );
        let h1 = full_overlay_hash(
            480,
            140,
            [0.0, 0.0, 480.0, 140.0],
            &[],
            &[],
            Some(&shifted_cap),
        );
        assert_ne!(h0, h1);

        for style in [
            CaptionBurnInStyle::Minimal,
            CaptionBurnInStyle::HighlightWord,
            CaptionBurnInStyle::Boxed,
        ] {
            let mut cap = base_cap.clone();
            cap.style = style;
            let buf =
                rasterize_full_overlay(480, 140, [0.0, 0.0, 480.0, 140.0], &[], &[], Some(&cap))
                    .expect("rasterize caption");
            let opaque = buf
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[3] > 64)
                .count();
            assert!(
                opaque > 400,
                "expected caption pixels for {style:?}, got {opaque}"
            );
        }
    }
}
