//! Isolated rich-text Markdown & syntax-highlighting adapter over `winc-preview`, `winc-typeset`,
//! and `winc-syntax`. Keeps all upstream crate types confined to this module so `ui.rs` only works
//! with simple rects, colors, and hit callbacks.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use winc_preview::markdown::{self, Markdown};
use winc_render::{Color, FontKind, Frame, Rect, Stroke};
use winc_syntax::{LineState, TokenKind, find as find_syntax, highlight_line};
use winc_typeset::{Colors, Cx, Env, ImageSlot, Item, LaidBlock, Memo, Out, margins, shift};

/// Action emitted when hovering/clicking interactive elements inside rich markdown.
#[derive(Debug, Clone)]
pub enum RichHit {
    Link { rect: Rect, url: String },
    CopyCode { rect: Rect, code: String },
}

/// Cached layout for a single rendered Markdown document.
pub struct RichMarkdownCache {
    doc_key: String,
    width_px: i32,
    dark: bool,
    base_size: f32,
    parsed: Markdown,
    blocks: Vec<(f32, LaidBlock)>,
    total_height: f32,
    memo: Memo,
    visible_scratch: Vec<u32>,
    last_code_rects: Vec<Rect>,
}

impl Default for RichMarkdownCache {
    fn default() -> Self {
        Self {
            doc_key: String::new(),
            width_px: 0,
            dark: false,
            base_size: 13.0,
            parsed: Markdown::default(),
            blocks: Vec::new(),
            total_height: 0.0,
            memo: Memo::default(),
            visible_scratch: Vec::new(),
            last_code_rects: Vec::new(),
        }
    }
}

impl RichMarkdownCache {
    pub fn invalidate(&mut self) {
        self.doc_key.clear();
        self.blocks.clear();
        self.total_height = 0.0;
        self.last_code_rects.clear();
    }

    /// Returns the index of the visible fenced code block under `(x, y)`, if any.
    /// Used by the event loop to skip redundant CPU redraws during mouse movement.
    pub fn hovered_code_index(&self, x: f32, y: f32) -> Option<usize> {
        self.last_code_rects.iter().position(|r| r.contains(x, y))
    }

    /// Ensure the markdown body (with YAML frontmatter stripped) is parsed and laid out for `width`.
    #[allow(clippy::too_many_arguments)]
    pub fn ensure_layout(
        &mut self,
        frame: &mut Frame<'_>,
        doc_key: &str,
        raw_md: &str,
        width: f32,
        base_size: f32,
        text: Color,
        muted: Color,
        accent: Color,
        surface: Color,
        dark: bool,
    ) -> f32 {
        let width_px = width.max(120.0).floor() as i32;
        if self.doc_key == doc_key
            && self.width_px == width_px
            && self.dark == dark
            && (self.base_size - base_size).abs() < 0.05
        {
            return self.total_height;
        }

        if self.doc_key != doc_key {
            let body = strip_frontmatter(raw_md);
            self.parsed = markdown::parse(body);
            self.doc_key = doc_key.to_string();
        }

        self.width_px = width_px;
        self.dark = dark;
        self.base_size = base_size;
        self.blocks.clear();

        let width_f = width_px as f32;
        let colors = Colors::new(text, muted, accent, dark);
        let images: HashMap<PathBuf, ImageSlot> = HashMap::new();
        let toggled: HashSet<u64> = HashSet::new();
        let image_path = |_url: &str| -> Option<PathBuf> { None };
        let token_fn = move |kind: TokenKind| syntax_color(kind, dark);

        let mut y = 0.0f32;
        let mut prev_bottom: Option<f32> = None;

        for block in &self.parsed.blocks {
            let (m_top, m_bottom) = margins(block, base_size, false);
            if let Some(below) = prev_bottom {
                y += below.max(m_top);
            }

            let mut out = Out::default();
            let mut cx = Cx {
                frame,
                base: base_size,
                token: &token_fn,
                surface,
                accent,
                colors,
                dark,
                images: &images,
                image_path: &image_path,
                wanted: Vec::new(),
                memo: &mut self.memo,
                toggled: &toggled,
                text: String::new(),
                chars: 0,
                raw: None,
                cell: None,
                preedit: false,
                line_numbers: false,
                tall: 420.0,
                repeat: 0,
                toggles: HashMap::new(),
                bleed: (0.0, 0.0),
            };
            let env = Env {
                color: text,
                depth: 0,
            };
            let flow = cx.block(block, 0.0, 0.0, width_f, env, &mut out);
            let block_text: Box<str> = cx.text.into_boxed_str();
            let chars = cx.chars;
            let mut laid = LaidBlock::new(
                flow.height,
                out.items,
                out.anchors,
                block_text,
                chars,
                Box::new([]),
            );
            laid.scrolls = out.scrolls;
            self.blocks.push((y, laid));
            y += flow.height;
            prev_bottom = Some(m_bottom);
        }

        self.total_height = y;
        self.total_height
    }

    /// Paint the laid-out rich Markdown at `(left, origin_y)` clipped to `clip`, returning interactive hits.
    pub fn draw(
        &mut self,
        frame: &mut Frame<'_>,
        left: f32,
        origin_y: f32,
        clip: Rect,
        cursor: (f32, f32),
        accent: Color,
        dark: bool,
    ) -> Vec<RichHit> {
        let mut hits = Vec::new();
        self.last_code_rects.clear();
        let vis_top = clip.y - origin_y;
        let vis_bot = clip.bottom() - origin_y;

        for (by, block) in &self.blocks {
            if by + block.height < vis_top || *by > vis_bot {
                continue;
            }
            let top = origin_y + *by;
            block.visible(vis_top - *by, vis_bot - *by, &mut self.visible_scratch);

            for &idx in &self.visible_scratch {
                let item = &block.items[idx as usize];
                let at = |r: &Rect| Rect::new(left + r.x, top + r.y, r.w, r.h);

                match item {
                    Item::Fill {
                        rect,
                        color,
                        radius,
                    } => frame.rect_clipped(at(rect), *color, *radius, clip),
                    Item::Corners { rect, color, radii } => {
                        frame.rect_corners(at(rect), *color, *radii, clip);
                    }
                    Item::Text {
                        x,
                        baseline,
                        text,
                        font,
                        faux,
                        size,
                        color,
                        ..
                    } => {
                        frame.text_faux(
                            *font,
                            *faux,
                            *size,
                            left + x,
                            top + baseline,
                            text,
                            *color,
                            clip,
                        );
                    }
                    Item::Path {
                        strokes,
                        width,
                        color,
                        ..
                    } => {
                        let moved: Vec<Stroke> = strokes
                            .iter()
                            .map(|&s| shift(s, left, top))
                            .collect();
                        frame.stroke(&moved, *width, *color, clip);
                    }
                    Item::Polygon { points, color, .. } => {
                        let moved: Vec<(f32, f32)> =
                            points.iter().map(|&(x, y)| (x + left, y + top)).collect();
                        frame.polygon(&moved, *color, clip);
                    }
                    Item::Check { rect, checked, .. } => {
                        let r = at(rect);
                        if *checked {
                            frame.rect_clipped(r, accent, 3.0, clip);
                            let check = [
                                Stroke::Line(r.x + r.w * 0.25, r.y + r.h * 0.52, r.x + r.w * 0.44, r.y + r.h * 0.72),
                                Stroke::Line(r.x + r.w * 0.44, r.y + r.h * 0.72, r.x + r.w * 0.76, r.y + r.h * 0.30),
                            ];
                            frame.stroke(&check, 1.5, Color::hex(0xFFFFFF), clip);
                        } else {
                            let border = if dark {
                                Color::hex(0xFFFFFF).alpha(0.28)
                            } else {
                                Color::hex(0x000000).alpha(0.24)
                            };
                            frame.stroke(
                                &winc_render::rounded_outline(r.x, r.y, r.w, r.h, 3.0),
                                1.2,
                                border,
                                clip,
                            );
                        }
                    }
                    Item::Link { rect, url } => {
                        let r = at(rect).intersect(clip);
                        if r.w > 0.0 && r.h > 0.0 && !url.starts_with('\u{1}') {
                            hits.push(RichHit::Link {
                                rect: r,
                                url: url.to_string(),
                            });
                        }
                    }
                    Item::Code { rect, text, .. } => {
                        let r = at(rect);
                        let vis_r = r.intersect(clip);
                        if vis_r.w > 0.0 && vis_r.h > 0.0 {
                            self.last_code_rects.push(vis_r);
                        }
                        if r.contains(cursor.0, cursor.1) && clip.contains(cursor.0, cursor.1) {
                            let btn = Rect::new(r.right() - 48.0, r.y + 6.0, 42.0, 22.0);
                            let bg = if dark {
                                Color::hex(0x2D323C)
                            } else {
                                Color::hex(0xFFFFFF)
                            };
                            let fg = if dark {
                                Color::hex(0xD8DCE3)
                            } else {
                                Color::hex(0x474E5B)
                            };
                            frame.rect_clipped(btn, bg, 5.0, clip);
                            frame.stroke(
                                &winc_render::rounded_outline(btn.x, btn.y, btn.w, btn.h, 5.0),
                                1.0,
                                fg.alpha(0.18),
                                clip,
                            );
                            let lw = frame.measure(FontKind::Ui, 10.5, "复制");
                            let m = frame.metrics(FontKind::Ui, 10.5);
                            let by = btn.y + (btn.h + m.ascent - m.descent) * 0.5;
                            frame.text(FontKind::Ui, 10.5, btn.x + (btn.w - lw) * 0.5, by, "复制", fg, clip);
                            hits.push(RichHit::CopyCode {
                                rect: btn.intersect(clip),
                                code: Arc::clone(text).to_string(),
                            });
                        }
                    }
                    Item::Image { .. } | Item::Spot { .. } | Item::Table { .. } => {}
                }
            }
        }

        hits
    }
}

/// Opaque syntax state re-exported through our isolated adapter.
pub type MdLineState = LineState;

pub fn initial_md_state() -> MdLineState {
    LineState::Normal
}

pub fn advance_md_state(line: &str, state: MdLineState) -> MdLineState {
    let Some(lang) = find_syntax("markdown") else {
        return state;
    };
    let chars: Vec<char> = line.chars().collect();
    let mut dummy = Vec::new();
    highlight_line(lang, &chars, state, &mut dummy)
}

/// Draw a single Markdown source line with `winc-syntax` highlighting inside our inline editor.
#[allow(clippy::too_many_arguments)]
pub fn draw_highlighted_md_line(
    frame: &mut Frame<'_>,
    line: &str,
    state: MdLineState,
    x: f32,
    baseline: f32,
    size: f32,
    dark: bool,
    clip: Rect,
) -> MdLineState {
    let Some(lang) = find_syntax("markdown") else {
        frame.text(
            FontKind::Mono,
            size,
            x,
            baseline,
            line,
            syntax_color(TokenKind::Text, dark),
            clip,
        );
        return state;
    };
    let chars: Vec<char> = line.chars().collect();
    let mut tokens = Vec::new();
    let next = highlight_line(lang, &chars, state, &mut tokens);
    let mut pen = x;
    let mut char_pos = 0usize;
    for tok in tokens {
        let start = (tok.start as usize).min(chars.len());
        let end = (tok.end as usize).min(chars.len());
        if start > char_pos {
            let plain: String = chars[char_pos..start].iter().collect();
            pen = frame.text(
                FontKind::Mono,
                size,
                pen,
                baseline,
                &plain,
                syntax_color(TokenKind::Text, dark),
                clip,
            );
        }
        if end > start {
            let seg: String = chars[start..end].iter().collect();
            pen = frame.text(
                FontKind::Mono,
                size,
                pen,
                baseline,
                &seg,
                syntax_color(tok.kind, dark),
                clip,
            );
        }
        char_pos = end;
    }
    if char_pos < chars.len() {
        let tail: String = chars[char_pos..].iter().collect();
        frame.text(
            FontKind::Mono,
            size,
            pen,
            baseline,
            &tail,
            syntax_color(TokenKind::Text, dark),
            clip,
        );
    }
    next
}

pub fn strip_frontmatter(raw: &str) -> &str {
    let trimmed = raw.trim_start_matches('\u{feff}');
    if let Some(after_open) = trimmed
        .strip_prefix("---\n")
        .or_else(|| trimmed.strip_prefix("---\r\n"))
    {
        if let Some(end_idx) = after_open.find("\n---") {
            let rest = &after_open[end_idx + 4..];
            return rest.trim_start_matches(['\r', '\n']);
        }
    }
    trimmed
}

/// Winc 晴昼 / 夜航 exact syntax palette (WCAG-calibrated).
pub fn syntax_color(kind: TokenKind, dark: bool) -> Color {
    if dark {
        match kind {
            TokenKind::Text => Color::hex(0xD4D8DF),
            TokenKind::Keyword => Color::hex(0xD7915C),
            TokenKind::Builtin | TokenKind::Type | TokenKind::Tag => Color::hex(0x6DDAD6),
            TokenKind::String | TokenKind::Escape | TokenKind::Inserted => Color::hex(0x75B18B),
            TokenKind::Number => Color::hex(0xC28EC4),
            TokenKind::Comment | TokenKind::Separator => Color::hex(0x7F8796),
            TokenKind::Function | TokenKind::Link | TokenKind::Heading => Color::hex(0x6FB7F0),
            TokenKind::Decorator | TokenKind::Warning | TokenKind::Emphasis => Color::hex(0xE4CF7A),
            TokenKind::Property | TokenKind::Attribute | TokenKind::Variable => Color::hex(0xF9AEB9),
            TokenKind::Strong => Color::hex(0xECEFF4),
            TokenKind::Deleted => Color::hex(0xEB7F6C),
        }
    } else {
        match kind {
            TokenKind::Text => Color::hex(0x24272E),
            TokenKind::Keyword => Color::hex(0xA43E3A),
            TokenKind::Builtin | TokenKind::Type | TokenKind::Tag => Color::hex(0x156686),
            TokenKind::String | TokenKind::Escape | TokenKind::Inserted => Color::hex(0x1D691A),
            TokenKind::Number => Color::hex(0x58309D),
            TokenKind::Comment | TokenKind::Separator => Color::hex(0x6B717D),
            TokenKind::Function | TokenKind::Link | TokenKind::Heading => Color::hex(0x0A59CA),
            TokenKind::Decorator | TokenKind::Warning | TokenKind::Emphasis => Color::hex(0x574504),
            TokenKind::Property | TokenKind::Attribute | TokenKind::Variable => Color::hex(0x7E2166),
            TokenKind::Strong => Color::hex(0x181A1F),
            TokenKind::Deleted => Color::hex(0xC2373A),
        }
    }
}
