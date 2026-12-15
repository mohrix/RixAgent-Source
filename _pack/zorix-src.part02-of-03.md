# zorixagent source — part 02/03
_files in this part are listed top to bottom in priority order_

=== FILE: crates/tui/src/ui.rs ===
````rust
//! 𖤍 𝙍𝙄𝙓Ø𝙏𝙃 𖤍 terminal UI: red-on-black, FSociety-flavoured.
//!
//! Design language
//! * one signature colour (`accent`) with a hot `glow` for things that are
//!   alive (cursor, active pulse, banner top) and a dark `edge` for structure;
//! * structure is drawn with thin box characters: gutters, tool cards, rules;
//! * the only animation is purposeful: a scanner pulse on the rule while the
//!   agent works, a breathing composer border, a blinking stream cursor and a
//!   short glitch + scan sweep on the idle banner;
//! * every glyph has an ASCII fallback through `util::sym` (`TERMAGENT_ASCII`).

use ratatui::layout::{Alignment, Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;

use rixagent_core::types::{ApprovalRequest, Effort, Risk};

use crate::app::{
    App, ChatState, Item, Live, ModelPicker, Overlay, Pane, Screen, SessionPicker, Status,
};
use crate::onboarding::{Onboarding, Step};
use crate::theme::{self, Palette};
use crate::util::{self, ellipsize, sym, word_width, wrap};

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    let p = &app.palette;
    // Paint the whole screen once so every themed cell shares the background.
    f.render_widget(
        Block::default().style(Style::default().bg(p.bg).fg(p.fg)),
        area,
    );
    match app.screen {
        Screen::Onboarding => draw_onboarding(f, app, area),
        Screen::Chat => draw_chat(f, app, area),
    }
    match &app.overlay {
        Overlay::None => {}
        Overlay::Models(picker) => draw_models(f, app, picker, area),
        Overlay::Sessions(picker) => draw_sessions(f, app, picker, area),
        Overlay::Help => draw_help(f, app, area),
    }
    if let Some(req) = &app.chat.pending {
        draw_approval(f, app, req, area);
    }
}

// ───────────────────────────── styles ─────────────────────────────────────

fn base(p: &Palette) -> Style {
    Style::default().fg(p.fg)
}

fn dim(p: &Palette) -> Style {
    Style::default().fg(p.dim)
}

fn accent(p: &Palette) -> Style {
    Style::default().fg(p.accent).add_modifier(Modifier::BOLD)
}

fn glow(p: &Palette) -> Style {
    Style::default().fg(p.glow).add_modifier(Modifier::BOLD)
}

fn edge(p: &Palette) -> Style {
    Style::default().fg(p.edge)
}

/// Inverse tag: dark text on a solid colour. Used for the brand mark, modal
/// title bars and the ERR badge.
fn tag(color: Color) -> Style {
    Style::default()
        .fg(Color::Black)
        .bg(color)
        .add_modifier(Modifier::BOLD)
}

/// Background of the highlighted row in any list.
fn sel_bg(p: &Palette) -> Color {
    theme::mix(p.panel, p.accent, 0.24)
}

/// Smooth 0..1..0 oscillation between two colours.
fn pulse(a: Color, b: Color, tick: usize, period: usize) -> Color {
    let period = period.max(2);
    let phase = (tick % period) as f32 / period as f32;
    let t = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
    theme::mix(a, b, t)
}

fn risk_style(p: &Palette, risk: Risk) -> (&'static str, Style) {
    match risk {
        Risk::Low => ("low", dim(p)),
        Risk::Medium => ("medium", Style::default().fg(p.warn)),
        Risk::High => (
            "high",
            Style::default().fg(p.err).add_modifier(Modifier::BOLD),
        ),
    }
}

// ───────────────────────────── line helpers ───────────────────────────────

fn spans_width(spans: &[Span<'_>]) -> usize {
    spans.iter().map(|s| word_width(&s.content)).sum()
}

fn hline(left: Vec<Span<'static>>, right: Vec<Span<'static>>, width: usize) -> Line<'static> {
    let gap = width.saturating_sub(spans_width(&left) + spans_width(&right));
    let mut spans = left;
    spans.push(Span::raw(" ".repeat(gap)));
    spans.extend(right);
    Line::from(spans)
}

/// Pad a line with `bg` up to `width` so it reads as a solid block.
fn fill(mut spans: Vec<Span<'static>>, width: usize, bg: Color) -> Line<'static> {
    let gap = width.saturating_sub(spans_width(&spans));
    if gap > 0 {
        spans.push(Span::styled(" ".repeat(gap), Style::default().bg(bg)));
    }
    Line::from(spans)
}

fn centered_line(mut spans: Vec<Span<'static>>, width: usize) -> Line<'static> {
    let pad = width.saturating_sub(spans_width(&spans)) / 2;
    spans.insert(0, Span::raw(" ".repeat(pad)));
    Line::from(spans)
}

/// `key action · key action` footer, keys in glow, actions dim.
fn hints(p: &Palette, pairs: &[(&str, &str)]) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    for (i, (key, desc)) in pairs.iter().enumerate() {
        if i > 0 {
            out.push(Span::styled(" · ", edge(p)));
        }
        out.push(Span::styled(
            (*key).to_string(),
            Style::default().fg(p.glow),
        ));
        if !desc.is_empty() {
            out.push(Span::styled(format!(" {desc}"), dim(p)));
        }
    }
    out
}

fn draw_row(f: &mut Frame, p: &Palette, line: Line<'static>, rect: Rect, selected: bool) {
    let style = if selected {
        Style::default().bg(sel_bg(p))
    } else {
        Style::default()
    };
    f.render_widget(Paragraph::new(line).style(style), rect);
}

fn marker(p: &Palette, selected: bool) -> Span<'static> {
    if selected {
        Span::styled(format!("{} ", sym("▸", ">")), glow(p))
    } else {
        Span::raw("  ")
    }
}

/// The signature rule under the header. Idle: a short bright cap. Working: a
/// scanner pulse sweeping across the full width.
fn rule_line(p: &Palette, width: usize, tick: usize, active: bool) -> Line<'static> {
    let heavy = sym("━", "=");
    let light = sym("─", "-");
    let mut spans = Vec::with_capacity(width);
    if active {
        let reach = 12isize;
        let head = ((tick * 2) % (width + 24)) as isize - reach;
        for i in 0..width {
            let d = (i as isize - head).abs();
            let t = 1.0 - d as f32 / reach as f32;
            if t > 0.0 {
                spans.push(Span::styled(
                    heavy,
                    Style::default().fg(theme::mix(p.edge, p.glow, t)),
                ));
            } else {
                spans.push(Span::styled(light, edge(p)));
            }
        }
    } else {
        for i in 0..width {
            if i < 4 {
                spans.push(Span::styled(heavy, Style::default().fg(p.accent)));
            } else {
                spans.push(Span::styled(light, edge(p)));
            }
        }
    }
    Line::from(spans)
}

fn brand(p: &Palette) -> Vec<Span<'static>> {
    vec![
        Span::raw(" "),
        Span::styled(" 𖤍 𝙍𝙄𝙓Ø𝙏𝙃 𖤍 ", tag(p.accent)),
        Span::styled(" 𖤍 𝙍𝙄𝙓Ø𝙏𝙃 𖤍", accent(p)),
        Span::styled(format!(" {} ", rixagent_core::VERSION), dim(p)),
    ]
}

fn status_spans(app: &App) -> Vec<Span<'static>> {
    let p = &app.palette;
    match app.chat.status {
        Status::Idle => vec![
            Span::styled(format!("{} ", sym("●", "*")), Style::default().fg(p.ok)),
            Span::styled("ready", dim(p)),
        ],
        Status::Waiting => vec![
            Span::styled(
                format!("{} ", sym("◆", "!")),
                Style::default().fg(p.warn).add_modifier(Modifier::BOLD),
            ),
            Span::styled("waiting for you", Style::default().fg(p.warn)),
        ],
        Status::Streaming => vec![
            Span::styled(
                format!("{} ", util::spinner(app.tick)),
                Style::default().fg(p.glow),
            ),
            Span::styled("working", Style::default().fg(p.accent)),
        ],
    }
}

// ───────────────────────────── chat screen ────────────────────────────────

struct Boot {
    model: String,
    effort: String,
}

fn draw_chat(f: &mut Frame, app: &App, area: Rect) {
    let p = &app.palette;
    let rows = Layout::vertical([
        Constraint::Length(1), // header
        Constraint::Length(1), // rule
        Constraint::Min(3),    // feed
        Constraint::Length(1), // notice
        Constraint::Length(3), // composer
        Constraint::Length(1), // footer
    ])
    .split(area);
    let (header, ruler, feed, notice, composer, footer) =
        (rows[0], rows[1], rows[2], rows[3], rows[4], rows[5]);

    let title = app
        .chat
        .session
        .as_ref()
        .map(|m| m.title.clone())
        .unwrap_or_else(|| "new session".into());
    let model = app
        .registry
        .model(&app.cfg.provider, &app.cfg.model)
        .map(|m| m.name.clone())
        .unwrap_or_else(|| app.cfg.model.clone());
    let effort = match (app.cfg.effort, app.chat.resolved) {
        (Effort::Auto, Some(r)) if r != Effort::Auto => {
            format!("auto→{}", r.label().to_lowercase())
        }
        (e, _) => e.label().to_lowercase(),
    };

    // header ----------------------------------------------------------------
    let mut left = brand(p);
    left.push(Span::styled(format!("{} ", sym("│", "|")), edge(p)));
    left.push(Span::styled(
        ellipsize(&title, (header.width as usize / 4).clamp(8, 40)),
        base(p),
    ));
    left.push(Span::raw("  "));
    let mut right = vec![
        Span::styled(model.clone(), glow(p)),
        Span::styled(format!(" · {effort} · "), dim(p)),
    ];
    right.extend(status_spans(app));
    right.push(Span::raw(" "));
    f.render_widget(
        Paragraph::new(hline(left, right, header.width as usize)),
        header,
    );
    f.render_widget(
        Paragraph::new(rule_line(
            p,
            ruler.width as usize,
            app.tick,
            app.chat.status == Status::Streaming,
        )),
        ruler,
    );

    // feed ------------------------------------------------------------------
    let boot = Boot {
        model: model.clone(),
        effort: effort.clone(),
    };
    let view = feed.height as usize;
    let lines = feed_lines(&app.chat, p, feed.width as usize, view, app.tick, &boot);
    let total = lines.len();
    let max_scroll = total.saturating_sub(view);
    let back = (app.chat.scroll_back as usize).min(max_scroll);
    let offset = max_scroll.saturating_sub(back);
    let mut paragraph = Paragraph::new(Text::from(lines));
    if offset > 0 {
        paragraph = paragraph.scroll((offset as u16, 0));
    }
    f.render_widget(paragraph, feed);
    if total > view && feed.width > 2 && view > 0 {
        draw_scrollbar(f, p, feed, total, view, offset, max_scroll);
    }

    // notice ----------------------------------------------------------------
    let notice_line = match &app.chat.notice {
        Some((text, at)) if at.elapsed().as_secs() < 4 => Line::from(vec![
            Span::styled(format!(" {} ", sym("▌", "|")), Style::default().fg(p.warn)),
            Span::styled(text.clone(), Style::default().fg(p.warn)),
        ]),
        _ if back > 0 => Line::from(vec![
            Span::styled(format!(" {} ", sym("▲", "^")), dim(p)),
            Span::styled(format!("{back} lines above the latest"), dim(p)),
        ]),
        _ => Line::from(""),
    };
    f.render_widget(Paragraph::new(notice_line), notice);

    // composer --------------------------------------------------------------
    let border = match app.chat.status {
        Status::Streaming => pulse(p.edge, p.glow, app.tick, 16),
        Status::Waiting => p.warn,
        Status::Idle if app.input.is_empty() => p.edge,
        Status::Idle => p.accent,
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border))
        .title(Line::from(vec![
            Span::raw(" "),
            Span::styled("root@rix", accent(p)),
            Span::styled(":", dim(p)),
            Span::styled("~", glow(p)),
            Span::raw(" "),
        ]));
    let inner = block.inner(composer);
    f.render_widget(block, composer);
    if composer.width >= 40 {
        let mode = match app.chat.status {
            Status::Idle => " ARMED ",
            Status::Streaming => " EXECUTING ",
            Status::Waiting => " AWAITING INPUT ",
        };
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                mode,
                Style::default().fg(border).add_modifier(Modifier::BOLD),
            )))
            .alignment(Alignment::Right),
            Rect {
                x: composer.x + 1,
                y: composer.y,
                width: composer.width.saturating_sub(2),
                height: 1,
            },
        );
    }
    if inner.width > 4 && inner.height > 0 {
        let avail = inner.width.saturating_sub(4) as usize;
        let value = app.input.value().replace('\n', "↵");
        let before = app.input.display_before_cursor().replace('\n', "↵");
        let before_w = word_width(&before);
        let shift = before_w.saturating_sub(avail.saturating_sub(1));
        let visible = util::slice_width(&value, shift, avail);
        let mut spans = vec![
            Span::raw(" "),
            Span::styled(sym("❯", ">"), glow(p)),
            Span::raw(" "),
        ];
        if value.is_empty() {
            spans.push(Span::styled(
                ellipsize("type a prompt, or / for commands", avail),
                dim(p).add_modifier(Modifier::ITALIC),
            ));
        } else {
            spans.push(Span::styled(visible, base(p)));
        }
        f.render_widget(
            Paragraph::new(Line::from(spans)),
            Rect { height: 1, ..inner },
        );
        if app.chat.pending.is_none()
            && matches!(app.overlay, Overlay::None)
            && app.chat.status == Status::Idle
        {
            let col = 3 + before_w.saturating_sub(shift);
            let x = inner.x + col.min(inner.width.saturating_sub(1) as usize) as u16;
            f.set_cursor_position((x, inner.y));
        }
    }

    // footer ----------------------------------------------------------------
    let pairs: &[(&str, &str)] = if app.slash_open {
        &[
            ("↑↓", "choose"),
            ("tab", "complete"),
            ("enter", "run"),
            ("esc", "close"),
        ]
    } else if app.chat.status == Status::Streaming {
        &[
            ("esc", "stop"),
            ("↑", "scroll"),
            ("^k", "models"),
            ("^s", "sessions"),
            ("^e", "effort"),
            ("^c", "quit"),
        ]
    } else {
        &[
            ("enter", "send"),
            ("/", "commands"),
            ("^k", "models"),
            ("^s", "sessions"),
            ("^t", "theme"),
            ("/help", ""),
        ]
    };
    let model_ref = app.registry.model(&app.cfg.provider, &app.cfg.model);
    let cost = model_ref.map(|m| app.chat.usage.cost(m));
    let mut right = Vec::new();
    if app.chat.usage.input + app.chat.usage.output > 0 {
        right.push(Span::styled(compact_tokens(app.chat.usage.input), base(p)));
        right.push(Span::styled(" in / ", dim(p)));
        right.push(Span::styled(compact_tokens(app.chat.usage.output), base(p)));
        right.push(Span::styled(" out", dim(p)));
        if let Some(c) = cost {
            right.push(Span::styled(
                format!(" · ${c:.4}"),
                Style::default().fg(p.warn),
            ));
        }
        right.push(Span::raw(" "));
    }
    let mut left = vec![Span::raw(" ")];
    left.extend(hints(p, pairs));
    f.render_widget(
        Paragraph::new(hline(left, right, footer.width as usize)),
        footer,
    );
    draw_slash_menu(f, app, composer, feed);
}

fn draw_scrollbar(
    f: &mut Frame,
    p: &Palette,
    feed: Rect,
    total: usize,
    view: usize,
    offset: usize,
    max_scroll: usize,
) {
    let thumb = (view * view / total).clamp(1, view);
    let top = if max_scroll == 0 {
        0
    } else {
        offset * (view - thumb) / max_scroll
    };
    let x = feed.x + feed.width - 1;
    let buf = f.buffer_mut();
    for row in 0..view {
        let y = feed.y + row as u16;
        let on = row >= top && row < top + thumb;
        let cell = &mut buf[(x, y)];
        if on {
            cell.set_symbol(sym("┃", "#")).set_fg(p.accent);
        } else {
            cell.set_symbol(sym("│", "|"))
                .set_fg(theme::mix(p.bg, p.edge, 0.5));
        }
    }
}

fn draw_slash_menu(f: &mut Frame, app: &App, anchor: Rect, area: Rect) {
    if !app.slash_open {
        return;
    }
    let matches = app.slash_matches();
    if matches.is_empty() {
        return;
    }
    let p = &app.palette;
    let visible = matches.len().min(8);
    let height = (visible as u16 + 2)
        .min(anchor.y.saturating_sub(area.y))
        .max(3);
    let width = anchor.width.saturating_sub(2).clamp(24, 72);
    let rect = Rect {
        x: anchor.x + 1,
        y: anchor.y.saturating_sub(height),
        width,
        height,
    };
    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(p.accent))
        .style(Style::default().bg(p.panel).fg(p.fg))
        .title(Line::from(vec![
            Span::raw(" "),
            Span::styled(" commands ", tag(p.accent)),
            Span::styled(format!(" {} ", matches.len()), dim(p)),
        ]));
    f.render_widget(block, rect);
    let inner = rect.inner(Margin::new(1, 1));
    let offset = util::window(matches.len(), app.slash_idx, visible);
    for (row, (command, description)) in matches.iter().skip(offset).take(visible).enumerate() {
        let idx = offset + row;
        let selected = idx == app.slash_idx;
        let y = inner.y + row as u16;
        let left = vec![
            marker(p, selected),
            Span::styled(
                format!("{command:<12}"),
                if selected { accent(p) } else { base(p) },
            ),
        ];
        let right = vec![
            Span::styled(
                ellipsize(description, inner.width.saturating_sub(16) as usize),
                dim(p),
            ),
            Span::raw(" "),
        ];
        draw_row(
            f,
            p,
            hline(left, right, inner.width as usize),
            Rect {
                y,
                height: 1,
                ..inner
            },
            selected,
        );
    }
}

fn compact_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1000 {
        format!("{:.1}K", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

// ───────────────────────────── feed ───────────────────────────────────────

fn feed_lines(
    chat: &ChatState,
    p: &Palette,
    width: usize,
    view: usize,
    tick: usize,
    boot: &Boot,
) -> Vec<Line<'static>> {
    let width = width.max(20);
    let inner = width.saturating_sub(2);
    let mut lines: Vec<Line<'static>> = Vec::new();
    let gutter = || Span::styled(format!("  {} ", sym("│", "|")), edge(p));
    let code_fg = theme::mix(p.fg, p.glow, 0.35);

    for (idx, item) in chat.items.iter().enumerate() {
        let live = idx + 1 == chat.items.len();
        match item {
            Item::User(text) => {
                let bg = p.panel;
                for (i, l) in wrap(text, inner.saturating_sub(2)).iter().enumerate() {
                    let prefix = if i == 0 {
                        format!(" {} ", sym("❯", ">"))
                    } else {
                        "   ".into()
                    };
                    lines.push(fill(
                        vec![
                            Span::styled(
                                prefix,
                                Style::default()
                                    .fg(p.glow)
                                    .bg(bg)
                                    .add_modifier(Modifier::BOLD),
                            ),
                            Span::styled(
                                l.clone(),
                                Style::default()
                                    .fg(p.fg)
                                    .bg(bg)
                                    .add_modifier(Modifier::BOLD),
                            ),
                        ],
                        width,
                        bg,
                    ));
                }
                lines.push(Line::from(""));
            }
            Item::Assistant(text) => {
                let streaming = live && chat.live == Live::Assistant;
                if !text.is_empty() || streaming {
                    lines.push(Line::from(vec![
                        Span::raw(" "),
                        Span::styled(sym("◆", "*"), Style::default().fg(p.glow)),
                        Span::styled(" rix", accent(p)),
                    ]));
                }
                let start = lines.len();
                let mut in_code = false;
                for l in text.lines() {
                    let trimmed = l.trim_start();
                    if trimmed.starts_with("```") {
                        in_code = !in_code;
                        if in_code {
                            let lang = trimmed.trim_start_matches('`').trim();
                            if !lang.is_empty() {
                                lines.push(Line::from(vec![
                                    gutter(),
                                    Span::styled(
                                        format!("{} {lang}", sym("▸", ">")),
                                        dim(p).add_modifier(Modifier::ITALIC),
                                    ),
                                ]));
                            }
                        }
                        continue;
                    }
                    if in_code {
                        for w in wrap(l, inner.saturating_sub(2)) {
                            lines.push(fill(
                                vec![
                                    gutter(),
                                    Span::styled(w, Style::default().fg(code_fg).bg(p.panel)),
                                ],
                                width,
                                p.panel,
                            ));
                        }
                        continue;
                    }
                    let (cleaned, bold) = clean_markdown(l);
                    if cleaned.trim().is_empty() {
                        lines.push(Line::from(vec![gutter()]));
                        continue;
                    }
                    let style = if bold { glow(p) } else { base(p) };
                    for (n, w) in wrap(&cleaned, inner.saturating_sub(2))
                        .into_iter()
                        .enumerate()
                    {
                        let mut spans = vec![gutter()];
                        let rest = if n == 0 {
                            w.strip_prefix("• ").map(str::to_string)
                        } else {
                            None
                        };
                        if let Some(rest) = rest {
                            spans.push(Span::styled(format!("{} ", sym("•", "*")), accent(p)));
                            spans.push(Span::styled(rest, style));
                        } else {
                            spans.push(Span::styled(w, style));
                        }
                        lines.push(Line::from(spans));
                    }
                }
                if streaming {
                    if lines.len() == start {
                        lines.push(Line::from(vec![gutter()]));
                    }
                    let on = (tick / 8) % 2 == 0;
                    if let Some(last) = lines.last_mut() {
                        last.spans.push(Span::styled(
                            if on { sym("█", "_") } else { " " },
                            Style::default().fg(p.glow),
                        ));
                    }
                }
                lines.push(Line::from(""));
            }
            Item::Reasoning(text) => {
                let wrapped = wrap(text, inner.saturating_sub(2));
                let mut shown: Vec<String> = wrapped.iter().take(6).cloned().collect();
                if wrapped.len() > 6 {
                    shown.push(format!("… {} more lines of reasoning", wrapped.len() - 6));
                }
                let beat = if live && chat.live == Live::Reasoning {
                    pulse(p.edge, p.glow, tick, 14)
                } else {
                    p.accent
                };
                for (i, l) in shown.iter().enumerate() {
                    let mut spans = Vec::new();
                    if i == 0 {
                        spans.push(Span::styled(
                            format!(" {} ", sym("✻", "*")),
                            Style::default().fg(beat),
                        ));
                        spans.push(Span::styled("thinking ", dim(p)));
                    } else {
                        spans.push(Span::raw("   "));
                    }
                    spans.push(Span::styled(
                        l.clone(),
                        Style::default().fg(p.dim).add_modifier(Modifier::ITALIC),
                    ));
                    lines.push(Line::from(spans));
                }
                lines.push(Line::from(""));
            }
            Item::Tool(card) => {
                let (risk_label, risk_style) = risk_style(p, card.risk);
                let status = if card.running {
                    Span::styled(util::spinner(tick).to_string(), Style::default().fg(p.glow))
                } else if card.ok {
                    Span::styled(
                        if card.elapsed_ms > 0 {
                            format!("{} {}ms", sym("✓", "ok"), card.elapsed_ms)
                        } else {
                            sym("✓", "ok").to_string()
                        },
                        Style::default().fg(p.ok),
                    )
                } else {
                    Span::styled(
                        sym("✖", "x"),
                        Style::default().fg(p.err).add_modifier(Modifier::BOLD),
                    )
                };
                let dot = if card.running {
                    pulse(p.edge, p.glow, tick, 12)
                } else if card.ok {
                    p.ok
                } else {
                    p.err
                };
                let has_output = !card.output.is_empty();
                let top = if has_output {
                    sym("┌─", "+-")
                } else {
                    sym("╶─", "--")
                };
                lines.push(Line::from(vec![
                    Span::raw(" "),
                    Span::styled(top, edge(p)),
                    Span::raw(" "),
                    Span::styled(sym("⏺", "*"), Style::default().fg(dot)),
                    Span::raw(" "),
                    Span::styled(card.name.clone(), base(p).add_modifier(Modifier::BOLD)),
                    Span::raw(" "),
                    Span::styled(ellipsize(&card.summary, (inner / 2).max(20)), dim(p)),
                    Span::raw(" "),
                    Span::styled(format!("[{risk_label}]"), risk_style),
                    Span::raw(" "),
                    status,
                ]));
                if has_output {
                    let mut out_lines: Vec<String> = Vec::new();
                    for l in card.output.lines().take(8) {
                        out_lines.extend(wrap(l, inner.saturating_sub(5)));
                    }
                    if card.output.lines().count() > 8 {
                        out_lines.push("…".into());
                    }
                    let style = if card.ok {
                        dim(p)
                    } else {
                        Style::default().fg(p.err)
                    };
                    let bar = format!(" {}  ", sym("│", "|"));
                    for l in out_lines {
                        lines.push(Line::from(vec![
                            Span::styled(bar.clone(), edge(p)),
                            Span::styled(l, style),
                        ]));
                    }
                    lines.push(Line::from(Span::styled(
                        format!(" {}", sym("└─", "+-")),
                        edge(p),
                    )));
                }
                lines.push(Line::from(""));
            }
            Item::Error(text) => {
                for (i, l) in wrap(text, inner.saturating_sub(6)).iter().enumerate() {
                    let lead = if i == 0 {
                        Span::styled(" ERR ", tag(p.err))
                    } else {
                        Span::raw("     ")
                    };
                    lines.push(Line::from(vec![
                        Span::raw(" "),
                        lead,
                        Span::raw(" "),
                        Span::styled(l.clone(), Style::default().fg(p.err)),
                    ]));
                }
                lines.push(Line::from(""));
            }
            Item::Info(text) => {
                for (i, l) in wrap(text, inner.saturating_sub(5)).into_iter().enumerate() {
                    lines.push(Line::from(vec![
                        Span::raw("  "),
                        Span::styled(if i == 0 { "// " } else { "   " }, edge(p)),
                        Span::styled(l, dim(p)),
                    ]));
                }
                lines.push(Line::from(""));
            }
        }
    }

    if chat.items.is_empty() {
        lines.extend(empty_state(p, width, view, tick, boot));
    }
    if chat.status == Status::Streaming && matches!(chat.items.last(), Some(Item::User(_))) {
        const VERBS: [&str; 4] = ["thinking", "tracing", "probing", "decoding"];
        let verb = VERBS[(tick / 30) % VERBS.len()];
        let dots = ".".repeat((tick / 5) % 4);
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(
                format!("{} ", util::spinner(tick)),
                Style::default().fg(p.glow),
            ),
            Span::styled(
                format!("{verb}{dots}"),
                Style::default().fg(p.dim).add_modifier(Modifier::ITALIC),
            ),
        ]));
    }
    lines
}

// ───────────────────────────── banner / empty state ───────────────────────

const BANNER: [&str; 6] = [
    "██████╗ ██╗██╗  ██╗",
    "██╔══██╗██║╚██╗██╔╝",
    "██████╔╝██║ ╚███╔╝ ",
    "██╔══██╗██║ ██╔██╗ ",
    "██║  ██║██║██╔╝ ██╗",
    "╚═╝  ╚═╝╚═╝╚═╝  ╚═╝",
];

const BANNER_ASCII: [&str; 3] = ["+-+ +-+ +-+", "|R| |I| |X|", "+-+ +-+ +-+"];

/// Split one banner row into runs so the solid glyphs get the gradient colour
/// and the box-drawing "shadow" glyphs get the dark edge colour.
fn banner_spans(row: &str, fill_color: Color, shadow: Color) -> Vec<Span<'static>> {
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut run = String::new();
    let mut run_solid = true;
    for ch in row.chars() {
        let solid = if ch == ' ' {
            run_solid
        } else {
            !matches!(ch, '╗' | '╔' | '║' | '═' | '╝' | '╚')
        };
        if !run.is_empty() && solid != run_solid {
            let color = if run_solid { fill_color } else { shadow };
            out.push(Span::styled(
                std::mem::take(&mut run),
                Style::default().fg(color),
            ));
        }
        run_solid = solid;
        run.push(ch);
    }
    if !run.is_empty() {
        let color = if run_solid { fill_color } else { shadow };
        out.push(Span::styled(run, Style::default().fg(color)));
    }
    out
}

fn banner_lines(p: &Palette, width: usize, tick: usize) -> Vec<Line<'static>> {
    let rows: &[&str] = if util::ascii() {
        &BANNER_ASCII
    } else {
        &BANNER
    };
    let n = rows.len();
    let banner_w = rows.iter().map(|r| word_width(r)).max().unwrap_or(0);
    let base_pad = width.saturating_sub(banner_w) / 2;
    // A bright row sweeps top to bottom, then rests for a few beats.
    let scan = (tick / 3) % (n + 8);
    // Every ~6s one row glitches sideways for four frames.
    let g = tick % 110;
    let glitch_row = if g < 4 {
        Some((tick / 110 * 5 + 1) % n)
    } else {
        None
    };
    let mut out = Vec::with_capacity(n);
    for (i, row) in rows.iter().enumerate() {
        let t = if n > 1 {
            i as f32 / (n - 1) as f32
        } else {
            0.0
        };
        let mut fill_color = theme::mix(p.glow, p.accent, t);
        let mut pad = base_pad as isize;
        if i == scan {
            fill_color = p.fg;
        }
        if glitch_row == Some(i) {
            fill_color = p.err;
            pad += if g % 2 == 0 { 1 } else { -1 };
        }
        let mut spans = vec![Span::raw(" ".repeat(pad.max(0) as usize))];
        spans.extend(banner_spans(row, fill_color, p.edge));
        out.push(Line::from(spans));
    }
    out
}

fn empty_state(
    p: &Palette,
    width: usize,
    view: usize,
    tick: usize,
    boot: &Boot,
) -> Vec<Line<'static>> {
    let tagline = centered_line(
        vec![
            Span::styled("𖤍 𝙍𝙄𝙓Ø𝙏𝙃 𖤍", accent(p)),
            Span::styled(" · your terminal agent", dim(p)),
        ],
        width,
    );
    let greeting = centered_line(
        vec![Span::styled(
            "hello, friend. the workspace is yours.",
            base(p).add_modifier(Modifier::ITALIC),
        )],
        width,
    );

    // Too small for the banner: a compact welcome.
    if view < 12 || width < 24 {
        return vec![
            Line::from(""),
            tagline,
            greeting,
            Line::from(""),
            centered_line(
                vec![Span::styled(
                    ellipsize("ctrl+k picks any model", width.saturating_sub(2)),
                    dim(p),
                )],
                width,
            ),
        ];
    }

    let mut out: Vec<Line<'static>> = Vec::new();
    out.extend(banner_lines(p, width, tick));
    out.push(Line::from(""));
    out.push(tagline);
    out.push(greeting);

    if view >= 21 {
        out.push(Line::from(""));
        // Boot lines type themselves in over the first couple of seconds.
        let tools = "read write edit ls glob grep bash todo webfetch";
        let entries: [(&str, String); 3] = [
            ("model", boot.model.clone()),
            ("effort", boot.effort.clone()),
            ("tools", tools.to_string()),
        ];
        let block_w = entries
            .iter()
            .map(|(_, v)| 6 + 9 + word_width(v).min(width.saturating_sub(24)))
            .max()
            .unwrap_or(0);
        let pad = " ".repeat(width.saturating_sub(block_w) / 2);
        let shown = tick / 5;
        for (i, (key, value)) in entries.iter().enumerate() {
            if i >= shown {
                out.push(Line::from(""));
                continue;
            }
            out.push(Line::from(vec![
                Span::raw(pad.clone()),
                Span::styled("[ ", edge(p)),
                Span::styled(
                    " ok",
                    Style::default().fg(p.ok).add_modifier(Modifier::BOLD),
                ),
                Span::styled(" ] ", edge(p)),
                Span::styled(format!("{key:<7}"), dim(p)),
                Span::styled(ellipsize(value, width.saturating_sub(24)), base(p)),
            ]));
        }
        out.push(Line::from(""));
        let tips = [
            "read src and explain how the config loads",
            "fix the failing test in tests/",
            "add a --quiet flag to the cli",
        ];
        let tip_w = tips.iter().map(|t| word_width(t) + 2).max().unwrap_or(0);
        let tip_pad = " ".repeat(width.saturating_sub(tip_w.min(width)) / 2);
        for tip in tips {
            out.push(Line::from(vec![
                Span::raw(tip_pad.clone()),
                Span::styled(sym("❯", ">"), glow(p)),
                Span::raw(" "),
                Span::styled(ellipsize(tip, width.saturating_sub(4)), dim(p)),
            ]));
        }
        out.push(Line::from(""));
        out.push(centered_line(
            vec![Span::styled(
                ellipsize(
                    "ctrl+k picks any model from any configured provider",
                    width.saturating_sub(2),
                ),
                edge(p),
            )],
            width,
        ));
    }

    // Float the block a little above the vertical centre.
    let top = view.saturating_sub(out.len()) / 3;
    let mut padded = vec![Line::from(""); top];
    padded.extend(out);
    padded
}

// ───────────────────────────── onboarding ─────────────────────────────────

fn draw_onboarding(f: &mut Frame, app: &App, area: Rect) {
    let p = &app.palette;
    let Some(ob) = &app.onboarding else {
        return;
    };
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(4),
        Constraint::Length(1),
    ])
    .split(area);
    let (header, ruler, steps, body, footer) = (rows[0], rows[1], rows[2], rows[3], rows[4]);

    let mut left = brand(p);
    left.push(Span::styled(
        if ob.reconfigure {
            "· configure"
        } else {
            "· first run"
        },
        dim(p),
    ));
    let flow: Vec<String> = step_entries(ob)
        .into_iter()
        .map(|(_, label)| label)
        .collect();
    let right = vec![Span::styled(format!("{} ", flow.join(" → ")), dim(p))];
    f.render_widget(
        Paragraph::new(hline(left, right, header.width as usize)),
        header,
    );
    f.render_widget(
        Paragraph::new(rule_line(p, ruler.width as usize, app.tick, false)),
        ruler,
    );
    f.render_widget(Paragraph::new(step_line(ob, p)), steps);

    match ob.step {
        Step::Provider => draw_provider_step(f, app, ob, body),
        Step::Key => draw_key_step(f, app, ob, body),
        Step::Model => draw_model_step(f, app, ob, body),
        Step::Effort => draw_effort_step(f, app, ob, body),
    }

    let pairs: &[(&str, &str)] = match ob.step {
        Step::Provider => &[
            ("type", "to search a provider"),
            ("↑↓", "choose"),
            ("enter", "select"),
            ("esc", "quit"),
        ],
        Step::Key => &[
            ("paste", "or type the key"),
            ("enter", "continue"),
            ("esc", "back"),
        ],
        Step::Model => &[
            ("type", "to filter models"),
            ("↑↓", "choose"),
            ("enter", "select"),
            ("esc", "back"),
        ],
        Step::Effort => &[
            ("↑↓", "choose reasoning effort"),
            ("enter", "start"),
            ("esc", "back"),
        ],
    };
    let mut spans = vec![Span::raw(" ")];
    spans.extend(hints(p, pairs));
    f.render_widget(Paragraph::new(Line::from(spans)), footer);
}

fn step_entries(_ob: &Onboarding) -> Vec<(Step, String)> {
    vec![
        (Step::Provider, "provider".to_string()),
        (Step::Key, "key".to_string()),
        (Step::Model, "model".to_string()),
        (Step::Effort, "effort".to_string()),
    ]
}

fn step_line(ob: &Onboarding, p: &Palette) -> Line<'static> {
    let entries = step_entries(ob);
    let current = entries
        .iter()
        .position(|(step, _)| *step == ob.step)
        .unwrap_or(0);
    let mut spans = vec![Span::raw(" ")];
    for (idx, (_, label)) in entries.iter().enumerate() {
        if idx > 0 {
            let done = idx <= current;
            spans.push(Span::styled(
                format!(" {} ", sym("───", "---")),
                Style::default().fg(if done { p.ok } else { p.edge }),
            ));
        }
        let (glyph, style) = if idx == current {
            (sym("◉", "@"), glow(p))
        } else if idx < current {
            (sym("✓", "+"), Style::default().fg(p.ok))
        } else {
            (sym("○", "o"), dim(p))
        };
        spans.push(Span::styled(format!("{glyph} "), style));
        spans.push(Span::styled(format!("{} {label}", idx + 1), style));
    }
    Line::from(spans)
}

fn body_area(area: Rect) -> Rect {
    Rect {
        x: area.x + 2,
        y: area.y,
        width: area.width.saturating_sub(4),
        height: area.height,
    }
}

fn draw_provider_step(f: &mut Frame, app: &App, ob: &Onboarding, area: Rect) {
    let p = &app.palette;
    let area = body_area(area);
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(2),
    ])
    .split(area);
    let (title, search, list) = (rows[0], rows[1], rows[2]);
    let providers = ob.providers(&app.registry);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Pick a provider", glow(p)),
            Span::styled(
                format!("  {} with tool calling · models.dev", providers.len()),
                dim(p),
            ),
        ])),
        title,
    );
    f.render_widget(search_line(&ob.query, p, "filter providers"), search);
    let height = list.height as usize;
    let offset = util::window(providers.len(), ob.sel, height);
    for (row, provider) in providers.iter().skip(offset).take(height).enumerate() {
        let idx = offset + row;
        let y = list.y + row as u16;
        let selected = idx == ob.sel;
        let name_style = if selected {
            accent(p)
        } else {
            base(p).add_modifier(Modifier::BOLD)
        };
        let key_badge = if app.cfg.direct_key(provider).is_some() {
            Span::styled(
                format!(" {} key ", sym("●", "*")),
                Style::default().fg(p.ok),
            )
        } else if provider.api.contains("127.0.0.1") || provider.api.contains("localhost") {
            Span::styled(" local ", dim(p))
        } else {
            Span::styled("", dim(p))
        };
        let right = vec![
            Span::styled(format!("{} models ", provider.models.len()), dim(p)),
            Span::styled(format!("{} ", provider.protocol.label()), dim(p)),
            key_badge,
        ];
        let left = vec![
            marker(p, selected),
            Span::styled(ellipsize(&provider.name, 32), name_style),
            Span::styled(format!("  {}", ellipsize(&provider.id, 26)), dim(p)),
        ];
        draw_row(
            f,
            p,
            hline(left, right, list.width as usize),
            Rect {
                y,
                height: 1,
                ..list
            },
            selected,
        );
    }
    if providers.is_empty() {
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "  no provider matches that search",
                dim(p),
            ))),
            Rect {
                y: list.y,
                height: 1,
                ..list
            },
        );
    }
}

fn draw_key_step(f: &mut Frame, app: &App, ob: &Onboarding, area: Rect) {
    let p = &app.palette;
    let area = body_area(area);
    let mut lines: Vec<Line<'static>> = Vec::new();
    let provider = ob.provider.as_ref();
    let name = provider.map(|pr| pr.name.clone()).unwrap_or_default();
    lines.push(Line::from(vec![
        Span::styled("Connect ", glow(p)),
        Span::styled(name, accent(p)),
    ]));
    lines.push(Line::from(""));
    if let Some(pr) = provider {
        if let Some(var) = pr.env.first() {
            let found = ob.env_found.as_deref() == Some(var.as_str());
            lines.push(Line::from(vec![
                Span::styled("  env ", dim(p)),
                Span::styled(var.clone(), Style::default().fg(p.fg)),
                Span::styled(
                    if found {
                        "  found in your environment"
                    } else {
                        "  not set"
                    },
                    Style::default().fg(if found { p.ok } else { p.dim }),
                ),
            ]));
        }
        lines.push(Line::from(vec![
            Span::styled("  endpoint ", dim(p)),
            Span::styled(pr.api.clone(), Style::default().fg(p.fg)),
        ]));
    }
    lines.push(Line::from(""));
    let saved = ob
        .provider
        .as_ref()
        .map(|provider| app.cfg.keys.contains_key(&provider.id))
        .unwrap_or(false);
    if saved {
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(
                "A key is saved. Paste a new key to replace it, or press Enter to keep it.",
                dim(p),
            ),
        ]));
        lines.push(Line::from(""));
    }
    lines.push(Line::from(vec![
        Span::styled("  Paste a key", base(p)),
        Span::styled(" (stored 0600 in ", dim(p)),
        Span::styled(
            rixagent_core::Config::path().display().to_string(),
            Style::default().fg(p.fg),
        ),
        Span::styled(")", dim(p)),
    ]));
    lines.push(Line::from(""));
    let key_row = lines.len() as u16;
    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled(sym("❯", ">"), glow(p)),
        Span::raw(" "),
        Span::styled(ob.key.masked(), Style::default().fg(p.accent)),
    ]));
    if let Some(notice) = &ob.notice {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(notice.clone(), Style::default().fg(p.warn)),
        ]));
    }
    f.render_widget(
        Paragraph::new(Text::from(lines)).wrap(Wrap { trim: false }),
        area,
    );
    let x = area.x + 4 + word_width(&ob.key.masked()).min(area.width as usize) as u16;
    f.set_cursor_position((x.min(area.x + area.width - 1), area.y + key_row));
}

fn draw_model_step(f: &mut Frame, app: &App, ob: &Onboarding, area: Rect) {
    let p = &app.palette;
    let area = body_area(area);
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(2),
    ])
    .split(area);
    let (title, search, list) = (rows[0], rows[1], rows[2]);
    let provider = ob
        .provider
        .as_ref()
        .map(|pr| pr.name.clone())
        .unwrap_or_default();
    let models = ob.models();
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Pick a model", glow(p)),
            Span::styled(
                format!("  {provider} · {} tool models", models.len()),
                dim(p),
            ),
        ])),
        title,
    );
    f.render_widget(search_line(&ob.query, p, "filter models"), search);
    let height = list.height as usize;
    let offset = util::window(models.len(), ob.sel, height);
    for (row, model) in models.iter().skip(offset).take(height).enumerate() {
        let idx = offset + row;
        let selected = idx == ob.sel;
        let left = vec![
            marker(p, selected),
            Span::styled(
                ellipsize(&model.name, 40),
                if selected { accent(p) } else { base(p) },
            ),
            Span::styled(format!("  {}", ellipsize(&model.id, 34)), dim(p)),
        ];
        let right = model_meta(
            p,
            model.reasoning,
            model.context,
            model.cost_in,
            model.cost_out,
        );
        draw_row(
            f,
            p,
            hline(left, right, list.width as usize),
            Rect {
                y: list.y + row as u16,
                height: 1,
                ..list
            },
            selected,
        );
    }
    if models.is_empty() {
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "  no model matches that search",
                dim(p),
            ))),
            Rect {
                y: list.y,
                height: 1,
                ..list
            },
        );
    }
}

/// `reasoning 200K ctx $3.00/$15.00` badges shared by the model lists.
fn model_meta(
    p: &Palette,
    reasoning: bool,
    context: u64,
    cost_in: impl Into<f64>,
    cost_out: impl Into<f64>,
) -> Vec<Span<'static>> {
    let (cost_in, cost_out): (f64, f64) = (cost_in.into(), cost_out.into());
    let mut out = Vec::new();
    if reasoning {
        out.push(Span::styled("reasoning ", Style::default().fg(p.glow)));
    }
    if context > 0 {
        out.push(Span::styled(
            format!("{} ctx ", compact_tokens(context)),
            dim(p),
        ));
    }
    if cost_in > 0.0 || cost_out > 0.0 {
        out.push(Span::styled(
            format!("${cost_in:.2}/${cost_out:.2} "),
            dim(p),
        ));
    }
    out
}

fn draw_effort_step(f: &mut Frame, app: &App, ob: &Onboarding, area: Rect) {
    let p = &app.palette;
    let area = body_area(area);
    let mut lines = vec![
        Line::from(vec![
            Span::styled("Reasoning effort", glow(p)),
            Span::styled(
                format!(
                    "  {} · {}",
                    ob.provider.as_ref().map(|x| x.name.as_str()).unwrap_or(""),
                    ob.model.as_ref().map(|m| m.name.as_str()).unwrap_or("")
                ),
                dim(p),
            ),
        ]),
        Line::from(""),
    ];
    let options = ob.effort_options();
    for (idx, effort) in options.iter().enumerate() {
        let selected = idx == ob.effort_sel;
        let desc = match effort {
            Effort::Auto => "picks low, medium or high per message",
            Effort::Low => "fast answers, short edits",
            Effort::Medium => "default balance",
            Effort::High => "multi-step tasks, debugging, design",
            Effort::Max => "deepest pass, slowest, highest cost",
        };
        // A small power meter: more bars for more effort.
        let bars = match effort {
            Effort::Auto => "◇◇◇◇",
            Effort::Low => "◆◇◇◇",
            Effort::Medium => "◆◆◇◇",
            Effort::High => "◆◆◆◇",
            Effort::Max => "◆◆◆◆",
        };
        let bars = if util::ascii() {
            bars.replace('◆', "#").replace('◇', ".")
        } else {
            bars.to_string()
        };
        lines.push(Line::from(vec![
            marker(p, selected),
            Span::styled(
                format!("{:<7}", effort.label()),
                if selected { accent(p) } else { base(p) },
            ),
            Span::styled(
                format!("{bars}  "),
                Style::default().fg(if selected { p.glow } else { p.edge }),
            ),
            Span::styled(desc, dim(p)),
        ]));
    }
    if options.len() == 1 {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled("this model does not expose reasoning levels", dim(p)),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled("enter starts the session", dim(p)),
    ]));
    f.render_widget(Paragraph::new(Text::from(lines)), area);
}

fn search_line(
    input: &crate::input::TextInput,
    p: &Palette,
    placeholder: &str,
) -> Paragraph<'static> {
    let text = if input.is_empty() {
        Span::styled(placeholder.to_string(), dim(p))
    } else {
        Span::styled(input.value(), base(p))
    };
    Paragraph::new(Line::from(vec![
        Span::raw("  "),
        Span::styled(sym("⌕", "/"), glow(p)),
        Span::raw(" "),
        text,
    ]))
}

// ───────────────────────────── overlays ───────────────────────────────────

fn centered(area: Rect, pct_x: u16, pct_y: u16) -> Rect {
    let vertical = Layout::vertical([
        Constraint::Percentage((100 - pct_y) / 2),
        Constraint::Percentage(pct_y),
        Constraint::Percentage((100 - pct_y) / 2),
    ])
    .split(area);
    let horizontal = Layout::horizontal([
        Constraint::Percentage((100 - pct_x) / 2),
        Constraint::Percentage(pct_x),
        Constraint::Percentage((100 - pct_x) / 2),
    ])
    .split(vertical[1]);
    horizontal[1]
}

fn center_rect(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width);
    let h = height.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

/// A modal frame: raised background, coloured border, inverse title tab.
fn panel_with(p: &Palette, title: Vec<Span<'static>>, border: Color) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border))
        .style(Style::default().bg(p.panel).fg(p.fg))
        .title(Line::from(title))
}

fn panel(p: &Palette, title: &str) -> Block<'static> {
    panel_with(
        p,
        vec![
            Span::raw(" "),
            Span::styled(format!(" {title} "), tag(p.accent)),
        ],
        p.accent,
    )
}

fn draw_models(f: &mut Frame, app: &App, picker: &ModelPicker, area: Rect) {
    let p = &app.palette;
    let providers_len = app.picker_provider_list(picker).len();
    let models_len = app.picker_model_list(picker).len();
    let rows = providers_len.max(models_len) + 6;
    let height = (rows as u16).clamp(12, (area.height as u32 * 86 / 100) as u16);
    let width = ((area.width as u32 * 92 / 100) as u16).max(56);
    let rect = center_rect(area, width, height);
    f.render_widget(Clear, rect);
    f.render_widget(panel(p, "models"), rect);
    let inner = rect.inner(Margin::new(1, 1));
    let rows = Layout::vertical([Constraint::Min(4), Constraint::Length(1)]).split(inner);
    let cols = Layout::horizontal([Constraint::Length(34), Constraint::Min(20)]).split(rows[0]);
    let (left, right) = (cols[0], cols[1]);

    let providers = app.picker_provider_list(picker);
    let models = app.picker_model_list(picker);
    let provider_rows = Layout::vertical([Constraint::Length(1), Constraint::Min(2)]).split(left);
    f.render_widget(
        search_line(&picker.provider_query, p, "filter providers"),
        provider_rows[0],
    );
    let list = provider_rows[1];
    let height = list.height as usize;
    let offset = util::window(providers.len(), picker.provider_sel, height);
    for (row, provider) in providers.iter().skip(offset).take(height).enumerate() {
        let idx = offset + row;
        let selected = idx == picker.provider_sel;
        let active = provider.id == app.cfg.provider;
        let cursor = selected && matches!(picker.pane, Pane::Providers);
        let left_spans = vec![
            marker(p, cursor),
            Span::styled(
                ellipsize(&provider.name, 18),
                if selected { accent(p) } else { base(p) },
            ),
            Span::styled(
                format!(" {}", if active { sym("●", "*") } else { " " }),
                Style::default().fg(p.ok),
            ),
        ];
        let right_spans = vec![Span::styled(format!("{} ", provider.models.len()), dim(p))];
        draw_row(
            f,
            p,
            hline(left_spans, right_spans, list.width as usize),
            Rect {
                y: list.y + row as u16,
                height: 1,
                ..list
            },
            cursor,
        );
    }

    let model_rows = Layout::vertical([Constraint::Length(1), Constraint::Min(2)]).split(right);
    let provider_name = providers
        .get(picker.provider_sel)
        .map(|pr| format!("{} · {} models", pr.name, pr.models.len()))
        .unwrap_or_else(|| "no provider".into());
    let search = if picker.model_query.is_empty() {
        Span::styled("  filter models", dim(p))
    } else {
        Span::styled(format!("  {}", picker.model_query.value()), base(p))
    };
    let hint = if matches!(picker.pane, Pane::Models) {
        Span::styled(" typing filters ", dim(p))
    } else {
        Span::styled("", dim(p))
    };
    let mut left = vec![search];
    left.push(Span::raw("  "));
    left.push(Span::styled(ellipsize(&provider_name, 40), glow(p)));
    f.render_widget(
        Paragraph::new(hline(left, vec![hint], model_rows[0].width as usize)),
        model_rows[0],
    );
    let list = model_rows[1];
    let height = list.height as usize;
    let offset = util::window(models.len(), picker.model_sel, height);
    for (row, model) in models.iter().skip(offset).take(height).enumerate() {
        let idx = offset + row;
        let selected = idx == picker.model_sel;
        let current = model.id == app.cfg.model
            && providers.get(picker.provider_sel).map(|pr| pr.id.as_str())
                == Some(app.cfg.provider.as_str());
        let cursor = selected && matches!(picker.pane, Pane::Models);
        let left_spans = vec![
            marker(p, cursor),
            Span::styled(
                ellipsize(&model.name, 34),
                if selected { accent(p) } else { base(p) },
            ),
            Span::styled(
                format!(" {}", if current { sym("●", "*") } else { " " }),
                Style::default().fg(p.ok),
            ),
        ];
        let right_spans = model_meta(
            p,
            model.reasoning,
            model.context,
            model.cost_in,
            model.cost_out,
        );
        draw_row(
            f,
            p,
            hline(left_spans, right_spans, list.width as usize),
            Rect {
                y: list.y + row as u16,
                height: 1,
                ..list
            },
            cursor,
        );
    }

    let effort = match (app.cfg.effort, app.chat.resolved) {
        (Effort::Auto, Some(r)) => format!("auto → {}", r.label()),
        (e, _) => e.label().to_string(),
    };
    let mut footer = vec![Span::raw(" ")];
    footer.extend(hints(
        p,
        &[
            ("tab", "switch pane"),
            ("↑↓", "move"),
            ("type", "to filter"),
            ("enter", "pick"),
        ],
    ));
    footer.push(Span::styled("  effort: ", dim(p)));
    footer.push(Span::styled(effort, accent(p)));
    footer.push(Span::styled(" · ctrl+e · esc close", dim(p)));
    f.render_widget(Paragraph::new(Line::from(footer)), rows[1]);
}

fn draw_sessions(f: &mut Frame, app: &App, picker: &SessionPicker, area: Rect) {
    let p = &app.palette;
    let height = (picker.items.len() as u16 + 5).clamp(8, (area.height as u32 * 74 / 100) as u16);
    let width = ((area.width as u32 * 76 / 100) as u16).max(50);
    let rect = center_rect(area, width, height);
    f.render_widget(Clear, rect);
    f.render_widget(panel(p, "sessions"), rect);
    let inner = rect.inner(Margin::new(1, 1));
    let rows = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(inner);
    let list = rows[0];
    if picker.items.is_empty() {
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    "no saved sessions yet · enter a prompt to start one",
                    dim(p),
                ),
            ])),
            list,
        );
    }
    let height = list.height as usize;
    let offset = util::window(picker.items.len(), picker.sel, height);
    for (row, meta) in picker.items.iter().skip(offset).take(height).enumerate() {
        let idx = offset + row;
        let selected = idx == picker.sel;
        let active = app
            .chat
            .session
            .as_ref()
            .map(|s| s.id == meta.id)
            .unwrap_or(false);
        let when = chrono::DateTime::from_timestamp(meta.created, 0)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        let left = vec![
            marker(p, selected),
            Span::styled(
                ellipsize(&meta.title, 40),
                if selected { accent(p) } else { base(p) },
            ),
            Span::styled(
                format!(" {}", if active { sym("●", "*") } else { " " }),
                Style::default().fg(p.ok),
            ),
        ];
        let right = vec![
            Span::styled(format!("{} ", meta.model), dim(p)),
            Span::styled(format!("{when} "), dim(p)),
        ];
        draw_row(
            f,
            p,
            hline(left, right, list.width as usize),
            Rect {
                y: list.y + row as u16,
                height: 1,
                ..list
            },
            selected,
        );
    }
    let mut footer = vec![Span::raw(" ")];
    footer.extend(hints(
        p,
        &[("enter", "load"), ("n", "new"), ("d", "delete")],
    ));
    if picker.confirm.is_some() {
        footer.push(Span::styled(
            "  press d again to delete",
            Style::default().fg(p.err).add_modifier(Modifier::BOLD),
        ));
    }
    footer.push(Span::styled(" · ", edge(p)));
    footer.push(Span::styled("esc", Style::default().fg(p.glow)));
    footer.push(Span::styled(" close", dim(p)));
    f.render_widget(Paragraph::new(Line::from(footer)), rows[1]);
}

fn draw_help(f: &mut Frame, app: &App, area: Rect) {
    let p = &app.palette;
    let rect = centered(area, 70, 70);
    f.render_widget(Clear, rect);
    f.render_widget(panel(p, "keys and commands"), rect);
    let inner = rect.inner(Margin::new(2, 1));
    let keys = [
        ("enter", "send the prompt"),
        ("esc", "stop the current turn / clear input"),
        ("ctrl+k", "model picker (all providers)"),
        ("ctrl+s", "sessions"),
        ("ctrl+e", "cycle effort: auto low medium high max"),
        ("ctrl+t", "cycle theme"),
        ("↑ ↓ / page", "scroll the conversation"),
        ("ctrl+c", "quit"),
        ("", ""),
        ("/model", "model picker"),
        ("/effort <level>", "set effort"),
        ("/sessions", "sessions"),
        ("/new", "fresh session"),
        ("/config", "re-run onboarding"),
        ("/key", "replace the API key"),
        ("/tools", "list tools"),
        ("/theme <name>", "switch theme"),
    ];
    let mut lines = Vec::new();
    for (key, desc) in keys {
        if key.is_empty() {
            lines.push(Line::from(Span::styled(
                sym("─", "-").repeat(inner.width as usize),
                edge(p),
            )));
            continue;
        }
        lines.push(Line::from(vec![
            Span::styled(format!("{key:<16}"), accent(p)),
            Span::styled(desc, base(p)),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("themes ", dim(p)),
        Span::styled(app.theme_names.join(" "), base(p)),
    ]));
    lines.push(Line::from(vec![
        Span::styled("tools  ", dim(p)),
        Span::styled("read write edit ls glob grep bash todo webfetch", base(p)),
    ]));
    f.render_widget(
        Paragraph::new(Text::from(lines)).wrap(Wrap { trim: false }),
        inner,
    );
}

fn draw_approval(f: &mut Frame, app: &App, req: &ApprovalRequest, area: Rect) {
    let p = &app.palette;
    let args_lines = serde_json::to_string_pretty(&req.args)
        .map(|raw| raw.lines().count())
        .unwrap_or(1)
        .min(8);
    let height = (args_lines as u16 + 10).clamp(12, area.height.saturating_sub(2));
    let width = ((area.width as u32 * 74 / 100) as u16).max(54);
    let rect = center_rect(area, width, height);
    f.render_widget(Clear, rect);
    let (risk_label, risk_style) = risk_style(p, req.risk);
    let (tag_color, border) = match req.risk {
        Risk::Low => (p.accent, p.accent),
        Risk::Medium => (p.warn, p.warn),
        // High risk: the frame throbs.
        Risk::High => (p.err, pulse(p.err, p.glow, app.tick, 10)),
    };
    let block = panel_with(
        p,
        vec![
            Span::raw(" "),
            Span::styled(format!(" {} approval ", sym("▲", "!")), tag(tag_color)),
            Span::styled(format!(" {risk_label} risk "), risk_style),
        ],
        border,
    );
    f.render_widget(block, rect);
    let inner = rect.inner(Margin::new(2, 1));
    let rows = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(inner);
    let mut lines = vec![
        Line::from(vec![
            Span::styled("tool  ", dim(p)),
            Span::styled(req.tool.clone(), accent(p)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("command  ", dim(p)),
            Span::styled(
                ellipsize(
                    req.summary
                        .strip_prefix(&format!("{}: ", req.tool))
                        .unwrap_or(&req.summary),
                    inner.width.saturating_sub(12) as usize,
                ),
                glow(p),
            ),
        ]),
        Line::from(""),
    ];
    let pretty = serde_json::to_string_pretty(&req.args).unwrap_or_default();
    for l in wrap(&pretty, (inner.width as usize).saturating_sub(2))
        .iter()
        .take(8)
    {
        lines.push(Line::from(Span::styled(format!("  {l}"), dim(p))));
    }
    lines.push(Line::from(""));
    f.render_widget(Paragraph::new(Text::from(lines)), rows[0]);
    let footer = Line::from(vec![
        Span::styled(
            "[y]",
            Style::default().fg(p.ok).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" approve   ", dim(p)),
        Span::styled(
            "[a]",
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" always allow this session   ", dim(p)),
        Span::styled(
            "[n]",
            Style::default().fg(p.err).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" deny", dim(p)),
    ]);
    f.render_widget(Paragraph::new(footer), rows[1]);
}

/// Terminal markdown: drop emphasis markers, keep headings bold, bullets round.
fn clean_markdown(line: &str) -> (String, bool) {
    let trimmed = line.trim_end();
    let mut text = trimmed.to_string();
    let mut bold = false;
    if text.trim_start().starts_with('#') {
        text = text
            .trim_start()
            .trim_start_matches('#')
            .trim_start()
            .to_string();
        bold = true;
    }
    if text.starts_with("**") && text.ends_with("**") && text.matches("**").count() == 2 {
        text = text
            .trim_start_matches("**")
            .trim_end_matches("**")
            .to_string();
        bold = true;
    }
    text = text.replace("**", "").replace('`', "");
    for (from, to) in [("- ", "• "), ("* ", "• ")] {
        if text.starts_with(from) {
            text = format!("{to}{}", &text[from.len()..]);
            break;
        }
    }
    (text, bold)
}
````

=== FILE: crates/tui/src/util.rs ===
```rust
pub const SPINNER: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
pub const SPINNER_ASCII: &[&str] = &["|", "/", "-", "\\"];

pub fn spinner(tick: usize) -> &'static str {
    let frames = if std::env::var("TERMAGENT_ASCII").is_ok() {
        SPINNER_ASCII
    } else {
        SPINNER
    };
    frames[tick % frames.len()]
}

/// Wrap a string to `width` columns, keeping explicit newlines.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim_end();
        if line.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut used = 0usize;
        for word in line.split(' ') {
            let w = word_width(word);
            if used == 0 {
                current.push_str(word);
                used = w;
            } else if used + 1 + w <= width {
                current.push(' ');
                current.push_str(word);
                used += 1 + w;
            } else {
                out.push(current);
                current = word.to_string();
                used = w;
            }
            while used > width && current.len() > 1 {
                // Hard-break unbroken tokens (paths, urls, code).
                let (head, tail) = split_at_width(&current, width);
                out.push(head);
                current = tail;
                used = word_width(&current);
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn split_at_width(s: &str, width: usize) -> (String, String) {
    let mut used = 0;
    let mut idx = 0;
    for (i, ch) in s.char_indices() {
        let w = ch.width().unwrap_or(1);
        if used + w > width {
            idx = i;
            break;
        }
        used += w;
        idx = i + ch.len_utf8();
    }
    (s[..idx].to_string(), s[idx..].to_string())
}

use unicode_width::UnicodeWidthChar;

pub fn word_width(s: &str) -> usize {
    s.chars().map(|c| c.width().unwrap_or(1)).sum()
}

pub fn ellipsize(s: &str, width: usize) -> String {
    if word_width(s) <= width {
        return s.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for ch in s.chars() {
        let w = ch.width().unwrap_or(1);
        if used + w + 1 > width {
            break;
        }
        out.push(ch);
        used += w;
    }
    out.push('…');
    out
}

/// Slice `s` by column width, skipping `skip` columns and taking `max` columns.
pub fn slice_width(s: &str, skip: usize, max: usize) -> String {
    let mut out = String::new();
    let mut col = 0usize;
    for ch in s.chars() {
        let w = ch.width().unwrap_or(1);
        if col < skip {
            col += w;
            continue;
        }
        if col + w > skip + max {
            break;
        }
        out.push(ch);
        col += w;
    }
    out
}

pub fn ascii() -> bool {
    std::env::var("TERMAGENT_ASCII").is_ok()
}

pub fn sym(unicode: &'static str, fallback: &'static str) -> &'static str {
    if ascii() {
        fallback
    } else {
        unicode
    }
}

pub fn window(len: usize, sel: usize, height: usize) -> usize {
    if len <= height || height == 0 {
        return 0;
    }
    sel.saturating_sub(height / 2).min(len - height)
}
```

=== FILE: crates/tui/src/worker.rs ===
```rust
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use rixagent_core::session::SessionMeta;
use rixagent_core::tools::ApproveFn;
use rixagent_core::types::{AgentEvent, ApprovalRequest};
use rixagent_core::{Agent, Config, Error, Registry, Session};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Default)]
pub struct Approvals {
    pub pending: Arc<Mutex<HashMap<String, std::sync::mpsc::Sender<bool>>>>,
    pub answered: Arc<Mutex<HashMap<String, bool>>>,
}

impl Approvals {
    pub fn answer(&self, id: &str, allow: bool) {
        let tx = self.pending.lock().ok().and_then(|mut map| map.remove(id));
        if let Some(tx) = tx {
            let _ = tx.send(allow);
        } else if let Ok(mut map) = self.answered.lock() {
            map.insert(id.to_string(), allow);
        }
    }
}

pub fn gate(approvals: Approvals) -> ApproveFn {
    Arc::new(move |req: ApprovalRequest| -> BoxFuture<'static, bool> {
        let approvals = approvals.clone();
        Box::pin(async move {
            let pre = approvals
                .answered
                .lock()
                .ok()
                .and_then(|mut map| map.remove(&req.id));
            if let Some(v) = pre {
                return v;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            if let Ok(mut map) = approvals.pending.lock() {
                map.insert(req.id.clone(), tx);
            }
            let id = req.id.clone();
            let waited = tokio::task::spawn_blocking(move || {
                rx.recv_timeout(Duration::from_secs(64)).unwrap_or(false)
            })
            .await
            .unwrap_or(false);
            if let Ok(mut map) = approvals.pending.lock() {
                map.remove(&id);
            }
            waited
        })
    })
}

#[derive(Debug)]
pub enum TuiEvent {
    Agent(AgentEvent),
    /// The session that is now on screen (start, new, or explicit load).
    Opened(SessionMeta),
    /// Title or metadata update for the session already on screen.
    Session(SessionMeta),
}

pub enum Command {
    Start(Config, Option<String>),
    Turn(String, CancellationToken),
    Reconfigure,
    LoadSession(String),
}

pub struct Worker {
    pub cfg: Config,
    pub registry: Registry,
    pub cwd: PathBuf,
    pub agent: Option<Agent>,
    pub events: tokio::sync::mpsc::UnboundedSender<AgentEvent>,
    pub ui: std::sync::mpsc::Sender<TuiEvent>,
    pub approvals: Approvals,
}

impl Worker {
    fn agent_for(&self, session: Session) -> Result<Agent, Error> {
        Agent::new(
            self.cfg.clone(),
            self.registry.clone(),
            session,
            self.events.clone(),
            gate(self.approvals.clone()),
        )
    }

    fn opened(&self, agent: &Agent) {
        let _ = self.ui.send(TuiEvent::Opened(agent.session.meta.clone()));
    }

    fn start(&mut self, session_id: Option<String>) -> Result<(), Error> {
        let session = match session_id {
            Some(id) => Session::open(&id)?,
            None => Session::new(
                &self.cwd,
                &self.cfg.provider,
                &self.cfg.model,
                self.cfg.effort,
            )?,
        };
        let agent = self.agent_for(session)?;
        self.opened(&agent);
        self.agent = Some(agent);
        Ok(())
    }

    pub async fn run(mut self, mut rx: UnboundedReceiver<Command>) {
        // The UI sends the first Start once a usable config exists.
        while let Some(cmd) = rx.recv().await {
            if let Err(e) = self.handle(cmd).await {
                let _ = self.events.send(AgentEvent::Error(e.to_string()));
            }
        }
    }

    async fn handle(&mut self, cmd: Command) -> Result<(), Error> {
        match cmd {
            Command::Start(cfg, session_id) => {
                self.cfg = cfg;
                self.start(session_id)
            }
            Command::Turn(text, cancel) => {
                let Some(agent) = self.agent.as_mut() else {
                    return Err(Error::Config("session is not ready".into()));
                };
                let result = agent.run_turn(&text, cancel).await;
                let meta = agent.session.meta.clone();
                let _ = self.ui.send(TuiEvent::Session(meta));
                // The agent emits its own error event for stream and tool failures.
                match result {
                    Ok(()) | Err(Error::Cancelled) => Ok(()),
                    Err(_) => Ok(()),
                }
            }
            Command::Reconfigure => {
                if let Some(agent) = self.agent.as_mut() {
                    agent.reconfigure(&self.cfg, &self.registry)?;
                    let meta = agent.session.meta.clone();
                    let _ = self.ui.send(TuiEvent::Session(meta));
                }
                Ok(())
            }
            Command::LoadSession(id) => {
                let session = Session::open(&id)?;
                let agent = self.agent_for(session)?;
                self.opened(&agent);
                self.agent = Some(agent);
                Ok(())
            }
        }
    }
}
```

=== FILE: crates/web/src/api.rs ===
```rust
use std::collections::HashMap;

use axum::extract::{Path, Query, Request, State as AxumState};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use rixagent_core::session::{self, Session};
use rixagent_core::{Effort, Registry};

use crate::state::State;

pub fn router(state: State) -> Router<State> {
    Router::new()
        .route("/api/state", get(get_state))
        .route("/api/models", get(get_models))
        .route("/api/onboard", post(onboard))
        .route("/api/model", post(set_model))
        .route("/api/registry/refresh", post(refresh_registry))
        .route("/api/sessions", get(list_sessions).post(new_session))
        .route(
            "/api/sessions/{id}",
            patch(rename_session).delete(delete_session),
        )
        .route("/api/sessions/{id}/events", get(session_events))
        .route_layer(middleware::from_fn_with_state(state, auth))
}

async fn auth(AxumState(state): AxumState<State>, req: Request, next: Next) -> Response {
    let token = req
        .headers()
        .get("x-rixagent-token")
        .and_then(|v| v.to_str().ok());
    if token != Some(state.token.as_str()) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "missing token"})),
        )
            .into_response();
    }
    next.run(req).await
}

fn bad(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({"error": message.into()}))).into_response()
}

async fn get_state(AxumState(state): AxumState<State>) -> Response {
    Json(state.snapshot().await).into_response()
}

async fn get_models(
    AxumState(state): AxumState<State>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let Some(id) = q.get("provider") else {
        return bad(
            StatusCode::BAD_REQUEST,
            "provider query parameter is required",
        );
    };
    let registry = state.registry.read().await;
    let Some(provider) = registry.provider(id) else {
        return bad(StatusCode::NOT_FOUND, format!("unknown provider {id}"));
    };
    Json(json!({
        "id": provider.id,
        "name": provider.name,
        "protocol": provider.protocol.label(),
        "env": provider.env,
        "api": provider.api,
        "models": provider.models,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct OnboardBody {
    provider: String,
    model: String,
    #[serde(default)]
    api_key: String,
    #[serde(default)]
    effort: Option<Effort>,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    project: Option<String>,
}

async fn onboard(AxumState(state): AxumState<State>, Json(body): Json<OnboardBody>) -> Response {
    let registry = state.registry.read().await.clone();
    let Some(provider) = registry.provider(&body.provider) else {
        return bad(
            StatusCode::BAD_REQUEST,
            format!("unknown provider {}", body.provider),
        );
    };
    if !provider.models.iter().any(|m| m.id == body.model) {
        return bad(
            StatusCode::BAD_REQUEST,
            format!("unknown model {}", body.model),
        );
    }
    let mut cfg = state.cfg.read().await.clone();
    cfg.provider = body.provider.clone();
    cfg.model = body.model.clone();
    cfg.effort = body.effort.unwrap_or(Effort::Auto);
    if !body.api_key.trim().is_empty() {
        cfg.keys
            .insert(body.provider.clone(), body.api_key.trim().to_string());
    }
    cfg.base_url = body
        .base_url
        .filter(|base| !base.trim().is_empty())
        .map(|base| base.trim().to_string());
    if let Some(project) = body.project.filter(|project| !project.trim().is_empty()) {
        cfg.project = Some(project.trim().to_string());
    } else if cfg.provider != body.provider {
        cfg.project = None;
    }
    if cfg.key_for(provider).is_none() {
        return bad(
            StatusCode::BAD_REQUEST,
            format!(
                "no key for {}; set {} or paste one",
                provider.name,
                provider
                    .env
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "an API key".into())
            ),
        );
    }
    if let Err(e) = cfg.save() {
        return bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    }
    *state.cfg.write().await = cfg;
    match state.start_agent(None).await {
        Ok(_) => Json(state.snapshot().await).into_response(),
        Err(e) => bad(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize)]
struct ModelBody {
    provider: String,
    model: String,
    #[serde(default)]
    effort: Option<Effort>,
}

async fn set_model(AxumState(state): AxumState<State>, Json(body): Json<ModelBody>) -> Response {
    let registry = state.registry.read().await.clone();
    let Some(provider) = registry.provider(&body.provider) else {
        return bad(
            StatusCode::BAD_REQUEST,
            format!("unknown provider {}", body.provider),
        );
    };
    let Some(model) = provider.models.iter().find(|m| m.id == body.model) else {
        return bad(
            StatusCode::BAD_REQUEST,
            format!("unknown model {}", body.model),
        );
    };
    {
        let mut cfg = state.cfg.write().await;
        if cfg.provider != body.provider {
            if body.provider != "custom" {
                cfg.base_url = None;
            }
            cfg.api_key.clear();
            cfg.project = None;
        }
        cfg.provider = body.provider.clone();
        cfg.model = body.model.clone();
        if let Some(effort) = body.effort {
            cfg.effort = effort;
        } else if !model.reasoning || model.efforts.is_empty() {
            cfg.effort = Effort::Auto;
        }
        if let Err(e) = cfg.save() {
            return bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
        }
    }
    let mut guard = state.agent.lock().await;
    if let Some(agent) = guard.as_mut() {
        let cfg = state.cfg.read().await.clone();
        if let Err(e) = agent.reconfigure(&cfg, &registry) {
            return bad(StatusCode::BAD_REQUEST, e.to_string());
        }
        let meta = agent.session.meta.clone();
        drop(guard);
        *state.session.write().await = Some(meta.clone());
        state.broadcast(json!({"type": "model", "provider": body.provider, "model": body.model, "effort": state.cfg.read().await.effort}));
        state.broadcast(
            json!({"type": "session", "session": crate::state::session_payload(&meta, None)}),
        );
    }
    Json(state.snapshot().await).into_response()
}

async fn refresh_registry(AxumState(state): AxumState<State>) -> Response {
    match Registry::refresh().await {
        Ok(registry) => {
            *state.registry.write().await = registry;
            Json(state.snapshot().await).into_response()
        }
        Err(e) => bad(StatusCode::BAD_GATEWAY, e.to_string()),
    }
}

async fn list_sessions(AxumState(state): AxumState<State>) -> Response {
    let list: Vec<Value> = session::list()
        .iter()
        .map(|m| {
            json!({
                "id": m.id,
                "title": m.title,
                "created": m.created,
                "provider": m.provider,
                "model": m.model,
                "effort": m.effort,
            })
        })
        .collect();
    Json(json!({"sessions": list, "current": state.session.read().await.clone()})).into_response()
}

async fn new_session(AxumState(state): AxumState<State>) -> Response {
    match state.start_agent(None).await {
        Ok(meta) => {
            Json(json!({"session": crate::state::session_payload(&meta, None)})).into_response()
        }
        Err(e) => bad(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn session_events(AxumState(state): AxumState<State>, Path(id): Path<String>) -> Response {
    let _ = &state;
    match Session::open(&id) {
        Ok(s) => Json(json!({
            "meta": s.meta,
            "events": s.events,
            "totals": {"input": s.totals.input, "output": s.totals.output},
        }))
        .into_response(),
        Err(e) => bad(StatusCode::NOT_FOUND, e.to_string()),
    }
}

#[derive(Deserialize)]
struct RenameBody {
    title: String,
}

async fn rename_session(Path(id): Path<String>, Json(body): Json<RenameBody>) -> Response {
    let title = body.title.trim();
    if title.is_empty() {
        return bad(StatusCode::BAD_REQUEST, "title is empty");
    }
    match session::rename(&id, title) {
        Ok(()) => Json(json!({"ok": true, "title": title})).into_response(),
        Err(e) => bad(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn delete_session(AxumState(state): AxumState<State>, Path(id): Path<String>) -> Response {
    if let Err(e) = session::delete(&id) {
        return bad(StatusCode::BAD_REQUEST, e.to_string());
    }
    let current = state.session.read().await.clone();
    if current.map(|m| m.id == id).unwrap_or(false) {
        let _ = state.start_agent(None).await;
    }
    Json(json!({"ok": true})).into_response()
}
```

=== FILE: crates/web/src/assets.rs ===
```rust
use axum::body::Body;
use axum::extract::State as AxumState;
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use include_dir::{include_dir, Dir};

use crate::state::State;

static DIST: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../web/dist");

pub async fn handler(AxumState(state): AxumState<State>, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };

    if let Some(file) = DIST.get_file(path) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        let bytes = file.contents();
        if path == "index.html" {
            return index(bytes, &state);
        }
        return Response::builder()
            .header(header::CONTENT_TYPE, mime.as_ref())
            .header(
                header::CACHE_CONTROL,
                if path.starts_with("assets/") {
                    "public, max-age=31536000, immutable"
                } else {
                    "no-store"
                },
            )
            .body(Body::from(bytes.to_vec()))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }

    // SPA routes fall back to the shell; missing files stay 404.
    if !path.contains('.') || path.starts_with("s/") {
        if let Some(file) = DIST.get_file("index.html") {
            return index(file.contents(), &state);
        }
    }
    (StatusCode::NOT_FOUND, "not found").into_response()
}

fn index(bytes: &[u8], state: &State) -> Response {
    let raw = String::from_utf8_lossy(bytes);
    let html = raw
        .replace("__TERMAGENT_TOKEN__", &state.token)
        .replace("__TERMAGENT_PORT__", &state.port.to_string());
    Response::builder()
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(html))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
```

=== FILE: crates/web/src/lib.rs ===
```rust
pub mod api;
pub mod assets;
pub mod state;
pub mod ws;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use axum::Router;
use rixagent_core::types::AgentEvent;
use rixagent_core::{Config, Registry};
use tokio::sync::{broadcast, RwLock};

pub use state::State;

pub fn build_state(cfg: Config, registry: Registry, cwd: std::path::PathBuf, port: u16) -> State {
    let (events, _) = broadcast::channel::<String>(2048);
    let (agent_tx, mut agent_rx) = tokio::sync::mpsc::unbounded_channel::<AgentEvent>();
    let broadcaster = events.clone();
    tokio::spawn(async move {
        while let Some(ev) = agent_rx.recv().await {
            if let Some(value) = state::event_json(&ev) {
                let _ = broadcaster.send(value.to_string());
            }
        }
    });

    State {
        cfg: Arc::new(RwLock::new(cfg)),
        registry: Arc::new(RwLock::new(registry)),
        agent: Arc::new(tokio::sync::Mutex::new(None)),
        session: Arc::new(RwLock::new(None)),
        totals: Arc::new(RwLock::new(Default::default())),
        approvals: Arc::new(state::WebApprovals::default()),
        events,
        cancel: Arc::new(Mutex::new(None)),
        busy: Arc::new(AtomicBool::new(false)),
        token: uuid::Uuid::new_v4().simple().to_string(),
        port,
        cwd,
        agent_tx,
    }
}

pub fn app(state: State) -> Router {
    Router::new()
        .merge(api::router(state.clone()))
        .merge(ws::router())
        .fallback(assets::handler)
        .with_state(state)
}

pub async fn serve(cfg: Config, registry: Registry, port: u16) -> rixagent_core::Result<()> {
    let cwd = std::env::current_dir()?;
    let configured = cfg.is_configured(&registry);
    let state = build_state(cfg, registry, cwd, port);
    if configured {
        if let Err(e) = state.start_agent(None).await {
            eprintln!("rixagent: {e}");
        }
    }

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| rixagent_core::Error::Config(format!("cannot bind 127.0.0.1:{port}: {e}")))?;
    println!("rixagent web: http://127.0.0.1:{port}  (local only, token protected)");
    axum::serve(listener, app(state))
        .await
        .map_err(|e| rixagent_core::Error::Http(e.to_string()))?;
    Ok(())
}
```

=== FILE: crates/web/src/state.rs ===
```rust
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use rixagent_core::session::{self, Session, SessionMeta};
use rixagent_core::tools::ApproveFn;
use rixagent_core::types::{AgentEvent, ApprovalRequest, Usage};
use rixagent_core::{Agent, Config, Registry};
use tokio::sync::{broadcast, oneshot, RwLock};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub struct WebApprovals {
    pub pending: Mutex<HashMap<String, oneshot::Sender<bool>>>,
}

impl WebApprovals {
    pub fn resolve(&self, id: &str, allow: bool) {
        if let Ok(mut map) = self.pending.lock() {
            if let Some(tx) = map.remove(id) {
                let _ = tx.send(allow);
            }
        }
    }
}

fn gate(approvals: Arc<WebApprovals>) -> ApproveFn {
    Arc::new(move |req: ApprovalRequest| -> BoxFuture<'static, bool> {
        let approvals = approvals.clone();
        Box::pin(async move {
            let (tx, rx) = oneshot::channel();
            if let Ok(mut map) = approvals.pending.lock() {
                map.insert(req.id.clone(), tx);
            }
            let result = tokio::time::timeout(Duration::from_secs(64), rx).await;
            if let Ok(mut map) = approvals.pending.lock() {
                map.remove(&req.id);
            }
            matches!(result, Ok(Ok(true)))
        })
    })
}

pub struct State {
    pub cfg: Arc<RwLock<Config>>,
    pub registry: Arc<RwLock<Registry>>,
    pub agent: Arc<tokio::sync::Mutex<Option<Agent>>>,
    pub session: Arc<RwLock<Option<SessionMeta>>>,
    pub totals: Arc<RwLock<Usage>>,
    pub approvals: Arc<WebApprovals>,
    pub events: broadcast::Sender<String>,
    pub cancel: Arc<Mutex<Option<CancellationToken>>>,
    pub busy: Arc<AtomicBool>,
    pub token: String,
    pub port: u16,
    pub cwd: PathBuf,
    pub agent_tx: tokio::sync::mpsc::UnboundedSender<AgentEvent>,
}

impl Clone for State {
    fn clone(&self) -> Self {
        State {
            cfg: self.cfg.clone(),
            registry: self.registry.clone(),
            agent: self.agent.clone(),
            session: self.session.clone(),
            totals: self.totals.clone(),
            approvals: self.approvals.clone(),
            events: self.events.clone(),
            cancel: self.cancel.clone(),
            busy: self.busy.clone(),
            token: self.token.clone(),
            port: self.port,
            cwd: self.cwd.clone(),
            agent_tx: self.agent_tx.clone(),
        }
    }
}

impl State {
    pub fn broadcast(&self, value: Value) {
        let _ = self.events.send(value.to_string());
    }

    pub fn configured(&self, cfg: &Config, registry: &Registry) -> bool {
        cfg.is_configured(registry)
    }

    pub async fn start_agent(
        &self,
        session_id: Option<String>,
    ) -> rixagent_core::Result<SessionMeta> {
        let cfg = self.cfg.read().await.clone();
        let registry = self.registry.read().await.clone();
        let session = match session_id {
            Some(id) => Session::open(&id)?,
            None => Session::new(&self.cwd, &cfg.provider, &cfg.model, cfg.effort)?,
        };
        let agent = Agent::new(
            cfg,
            registry,
            session,
            self.agent_tx.clone(),
            gate(self.approvals.clone()),
        )?;
        let meta = agent.session.meta.clone();
        if let Some(token) = self.cancel.lock().ok().and_then(|mut c| c.take()) {
            token.cancel();
        }
        *self.agent.lock().await = Some(agent);
        *self.session.write().await = Some(meta.clone());
        *self.totals.write().await = Usage::default();
        self.broadcast(json!({"type": "session", "session": session_payload(&meta, None)}));
        Ok(meta)
    }

    pub async fn session_payload(&self) -> Value {
        let meta = self.session.read().await.clone();
        match meta {
            Some(meta) => {
                let events = Session::open(&meta.id)
                    .map(|s| s.events)
                    .unwrap_or_default();
                session_payload(&meta, Some(&events))
            }
            None => Value::Null,
        }
    }

    pub async fn snapshot(&self) -> Value {
        let cfg = self.cfg.read().await.clone();
        let registry = self.registry.read().await.clone();
        let configured = cfg.is_configured(&registry);
        let providers: Vec<Value> = registry
            .providers
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "name": p.name,
                    "protocol": p.protocol.label(),
                    "env": p.env,
                    "api": p.api,
                    "configured": cfg.key_for(p).is_some(),
                    "keySet": cfg.direct_key(p).is_some(),
                    "local": p.api.contains("127.0.0.1") || p.api.contains("localhost"),
                    "envSet": p.env.iter().any(|v| {
                        std::env::var(v).map(|s| !s.is_empty()).unwrap_or(false)
                    }),
                    "models": p.models.len(),
                    "reasoningModels": p.models.iter().filter(|m| m.reasoning).count(),
                })
            })
            .collect();
        let sessions: Vec<Value> = session::list()
            .iter()
            .map(|m| {
                json!({
                    "id": m.id,
                    "title": m.title,
                    "created": m.created,
                    "provider": m.provider,
                    "model": m.model,
                    "effort": m.effort,
                })
            })
            .collect();
        let current = self.session_payload().await;
        let totals = *self.totals.read().await;
        let model = registry.model(&cfg.provider, &cfg.model).cloned();
        json!({
            "version": rixagent_core::VERSION,
            "configured": configured,
            "provider": cfg.provider,
            "model": cfg.model,
            "modelName": model.as_ref().map(|m| m.name.clone()),
            "reasoning": model.as_ref().map(|m| m.reasoning).unwrap_or(false),
            "efforts": model.as_ref().map(|m| m.effort_values()).unwrap_or_default(),
            "effort": cfg.effort,
            "autoApprove": cfg.auto_approve,
            "theme": cfg.theme,
            "providers": providers,
            "sessions": sessions,
            "session": current,
            "totals": {"input": totals.input, "output": totals.output},
            "registry": {"source": registry.source, "fetchedAt": registry.fetched_at, "providers": registry.providers.len(), "models": registry.total_models()},
            "busy": self.busy.load(Ordering::SeqCst),
        })
    }
}

pub fn session_payload(meta: &SessionMeta, events: Option<&[session::Stored]>) -> Value {
    json!({
        "id": meta.id,
        "title": meta.title,
        "created": meta.created,
        "cwd": meta.cwd,
        "provider": meta.provider,
        "model": meta.model,
        "effort": meta.effort,
        "events": events.map(|e| serde_json::to_value(e).unwrap_or(Value::Null)),
    })
}

pub fn event_json(ev: &AgentEvent) -> Option<Value> {
    let value = match ev {
        AgentEvent::Text(delta) => json!({"type": "text", "delta": delta}),
        AgentEvent::Reasoning(delta) => json!({"type": "reasoning", "delta": delta}),
        AgentEvent::Effort(effort) => json!({"type": "effort", "value": effort}),
        AgentEvent::ToolStart {
            id,
            name,
            args,
            risk,
        } => json!({
            "type": "tool_start",
            "id": id,
            "name": name,
            "summary": rixagent_core::safety::summarize_args(args),
            "args": args,
            "risk": risk,
        }),
        AgentEvent::ToolResult {
            id,
            ok,
            output,
            duration_ms,
        } => json!({
            "type": "tool_result",
            "id": id,
            "ok": ok,
            "output": output,
            "duration_ms": duration_ms,
        }),
        AgentEvent::Approval(req) => json!({
            "type": "approval",
            "id": req.id,
            "tool": req.tool,
            "summary": req.summary,
            "args": req.args,
            "risk": req.risk,
        }),
        AgentEvent::Usage(usage) => {
            json!({"type": "usage", "input": usage.input, "output_tokens": usage.output})
        }
        AgentEvent::Done => json!({"type": "done"}),
        AgentEvent::Error(message) => json!({"type": "error", "message": message}),
    };
    Some(value)
}
```

=== FILE: crates/web/src/ws.rs ===
```rust
use std::collections::HashMap;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State as AxumState};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use rixagent_core::{session, Effort};
use tokio::sync::broadcast::error::RecvError;
use tokio_util::sync::CancellationToken;

use crate::state::State;

pub fn router() -> Router<State> {
    Router::new().route("/ws", get(upgrade))
}

async fn upgrade(
    ws: WebSocketUpgrade,
    AxumState(state): AxumState<State>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    if !query
        .get("token")
        .map(|t| t == &state.token)
        .unwrap_or(false)
    {
        return (StatusCode::UNAUTHORIZED, "invalid token").into_response();
    }
    if let Some(origin) = headers.get("origin").and_then(|v| v.to_str().ok()) {
        let allowed = origin == format!("http://127.0.0.1:{}", state.port)
            || origin == format!("http://localhost:{}", state.port);
        if !allowed {
            return (StatusCode::FORBIDDEN, "origin not allowed").into_response();
        }
    }
    ws.on_upgrade(move |socket| handle(socket, state))
}

async fn handle(socket: WebSocket, state: State) {
    let (mut sink, mut stream) = socket.split();
    let hello = json!({"type": "hello", "state": state.snapshot().await});
    if sink
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    let mut events = state.events.subscribe();
    loop {
        tokio::select! {
            broadcast = events.recv() => {
                match broadcast {
                    Ok(text) => {
                        if sink.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => break,
                }
            }
            incoming = stream.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        handle_client(&state, text.as_str()).await;
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

async fn handle_client(state: &State, raw: &str) {
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        state.broadcast(json!({"type": "error", "message": "invalid json"}));
        return;
    };
    let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "message" => {
            let text = value
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if text.is_empty() {
                return;
            }
            if state
                .busy
                .compare_exchange(
                    false,
                    true,
                    std::sync::atomic::Ordering::SeqCst,
                    std::sync::atomic::Ordering::SeqCst,
                )
                .is_err()
            {
                state.broadcast(json!({"type": "error", "message": "a turn is already running"}));
                return;
            }
            let token = CancellationToken::new();
            if let Ok(mut slot) = state.cancel.lock() {
                *slot = Some(token.clone());
            }
            let st = state.clone();
            tokio::spawn(async move {
                let (result, totals, meta) = {
                    let mut guard = st.agent.lock().await;
                    match guard.as_mut() {
                        Some(agent) => {
                            let result = agent.run_turn(&text, token).await;
                            (
                                Some(result),
                                Some(agent.totals()),
                                Some(agent.session.meta.clone()),
                            )
                        }
                        None => (None, None, None),
                    }
                };
                st.busy.store(false, std::sync::atomic::Ordering::SeqCst);
                if let Some(totals) = totals {
                    *st.totals.write().await = totals;
                }
                if let Some(meta) = meta {
                    *st.session.write().await = Some(meta.clone());
                    st.broadcast(json!({"type": "session", "session": crate::state::session_payload(&meta, None)}));
                }
                match result {
                    Some(Ok(())) | Some(Err(rixagent_core::Error::Cancelled)) => {}
                    Some(Err(e)) => {
                        st.broadcast(json!({"type": "error", "message": e.to_string()}))
                    }
                    None => {
                        st.broadcast(json!({"type": "error", "message": "session is not ready"}))
                    }
                }
                st.broadcast(json!({"type": "busy", "busy": false}));
            });
        }
        "approve" => {
            let id = value.get("id").and_then(Value::as_str).unwrap_or("");
            let allow = value.get("allow").and_then(Value::as_bool).unwrap_or(false);
            state.approvals.resolve(id, allow);
        }
        "cancel" => {
            if let Ok(slot) = state.cancel.lock() {
                if let Some(token) = slot.as_ref() {
                    token.cancel();
                }
            }
        }
        "set_model" => {
            let provider = value
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let model = value
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let effort = value
                .get("effort")
                .and_then(Value::as_str)
                .and_then(|e| e.parse::<Effort>().ok());
            let st = state.clone();
            tokio::spawn(async move {
                if let Err(e) = apply_model(&st, provider, model, effort).await {
                    st.broadcast(json!({"type": "error", "message": e}));
                }
            });
        }
        "new_session" => {
            let st = state.clone();
            tokio::spawn(async move {
                match st.start_agent(None).await {
                    Ok(meta) => st.broadcast(json!({
                        "type": "session",
                        "session": crate::state::session_payload(&meta, Some(&[])),
                    })),
                    Err(e) => st.broadcast(json!({"type": "error", "message": e.to_string()})),
                }
            });
        }
        "load_session" => {
            let id = value
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let st = state.clone();
            tokio::spawn(async move {
                match st.start_agent(Some(id)).await {
                    Ok(meta) => {
                        let events = session::Session::open(&meta.id)
                            .map(|s| s.events)
                            .unwrap_or_default();
                        st.broadcast(json!({
                            "type": "session",
                            "session": crate::state::session_payload(&meta, Some(&events)),
                        }));
                    }
                    Err(e) => st.broadcast(json!({"type": "error", "message": e.to_string()})),
                }
            });
        }
        "rename" => {
            let id = value
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let title = value
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if let Err(e) = session::rename(&id, &title) {
                state.broadcast(json!({"type": "error", "message": e.to_string()}));
            } else {
                state.broadcast(json!({"type": "renamed", "id": id, "title": title}));
            }
        }
        _ => {
            state.broadcast(json!({"type": "error", "message": format!("unknown message {kind}")}))
        }
    }
}

async fn apply_model(
    state: &State,
    provider: String,
    model: String,
    effort: Option<Effort>,
) -> Result<(), String> {
    let registry = state.registry.read().await.clone();
    let Some(p) = registry.provider(&provider) else {
        return Err(format!("unknown provider {provider}"));
    };
    let Some(m) = p.models.iter().find(|m| m.id == model) else {
        return Err(format!("unknown model {model}"));
    };
    {
        let mut cfg = state.cfg.write().await;
        if cfg.provider != provider {
            if provider != "custom" {
                cfg.base_url = None;
            }
            cfg.api_key.clear();
            cfg.project = None;
        }
        cfg.provider = provider.clone();
        cfg.model = model.clone();
        if let Some(effort) = effort {
            cfg.effort = effort;
        } else if !m.reasoning || m.efforts.is_empty() {
            cfg.effort = Effort::Auto;
        }
        cfg.save().map_err(|e| e.to_string())?;
    }
    let mut guard = state.agent.lock().await;
    if let Some(agent) = guard.as_mut() {
        let cfg = state.cfg.read().await.clone();
        agent
            .reconfigure(&cfg, &registry)
            .map_err(|e| e.to_string())?;
        let meta = agent.session.meta.clone();
        drop(guard);
        *state.session.write().await = Some(meta);
        let cfg = state.cfg.read().await.clone();
        state.broadcast(
            json!({"type": "model", "provider": provider, "model": model, "effort": cfg.effort}),
        );
    }
    Ok(())
}
```

=== FILE: web/src/App.tsx ===
```tsx
import { useEffect, useRef, useState } from "react";
import { AnimatePresence, MotionConfig, motion } from "motion/react";
import { ArrowClockwise, ArrowRight, X } from "@phosphor-icons/react";
import { ApprovalPanel } from "@/components/ApprovalPanel";
import { Brand } from "@/components/Brand";
import { Composer } from "@/components/Composer";
import { MessageList } from "@/components/MessageList";
import { ModelDialog } from "@/components/ModelDialog";
import { Onboarding } from "@/components/Onboarding";
import { Sidebar } from "@/components/Sidebar";
import { TopBar } from "@/components/TopBar";
import { Button } from "@/components/ui/button";
import { useAgent } from "@/hooks/useAgent";
import { booted } from "@/lib/termagent";

function NotServed() {
  return (
    <div className="relative grid min-h-dvh place-items-center px-6">
      <div className="haze" />
      <div className="relative z-10 w-full max-w-[480px] rounded-[14px] bg-panel p-7">
        <Brand />
        <h1 className="mt-6 text-[20px] font-medium text-ink">Start the local server</h1>
        <p className="mt-2 text-[13px] leading-6 text-dim">
          This page is a static build. The chat needs the termagent process that serves it.
        </p>
        <pre className="mono mt-4 rounded-md bg-black/40 px-3 py-2.5 text-[12px] text-ink">
          termagent --web
        </pre>
        <p className="mt-3 text-[11.5px] leading-5 text-faint">
          Then open http://127.0.0.1:6033. The server binds to loopback only and mints a fresh
          token each boot.
        </p>
      </div>
    </div>
  );
}

function Boot() {
  return (
    <div className="flex min-h-dvh">
      <div className="hidden w-[276px] shrink-0 border-r border-line/70 bg-[#0a0a0c] p-4 md:block">
        <div className="h-8 w-32 animate-pulse rounded bg-white/[0.05]" />
        <div className="mt-6 h-9 w-full animate-pulse rounded-md bg-white/[0.04]" />
        <div className="mt-6 space-y-2">
          {Array.from({ length: 6 }).map((_, index) => (
            <div key={index} className="h-10 animate-pulse rounded-md bg-white/[0.03]" />
          ))}
        </div>
      </div>
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="h-14 border-b border-line/70" />
        <div className="mx-auto w-full max-w-[880px] flex-1 space-y-4 px-6 py-8">
          {Array.from({ length: 4 }).map((_, index) => (
            <div key={index} className="h-20 animate-pulse rounded-md bg-white/[0.03]" />
          ))}
        </div>
        <div className="mx-auto w-full max-w-[880px] px-6 pb-6">
          <div className="h-24 animate-pulse rounded-[12px] bg-panel" />
        </div>
      </div>
    </div>
  );
}

function Suggestions({ onPick }: { onPick: (text: string) => void }) {
  const prompts = [
    "Read this repo and explain how it is put together",
    "Run the tests and fix whatever fails",
    "Add a --json flag to the CLI",
  ];
  return (
    <div className="pt-8">
      <p className="mono mb-3 text-[10px] uppercase tracking-[0.16em] text-faint">
        Start here
      </p>
      <div className="space-y-2">
        {prompts.map((prompt) => (
          <button
            key={prompt}
            type="button"
            onClick={() => onPick(prompt)}
            className="group flex w-full items-center gap-3 rounded-md bg-white/[0.025] px-3.5 py-3 text-left transition-colors hover:bg-white/[0.055] active:scale-[0.995]"
          >
            <span className="text-[13px] text-ink/90">{prompt}</span>
            <ArrowRight
              size={14}
              weight="bold"
              className="ml-auto shrink-0 text-faint transition-transform group-hover:translate-x-0.5 group-hover:text-brand"
            />
          </button>
        ))}
      </div>
    </div>
  );
}

function Gateway() {
  const agent = useAgent();
  const [onboarding, setOnboarding] = useState(false);
  const [onboardProvider, setOnboardProvider] = useState<string | undefined>(undefined);
  const [modelsOpen, setModelsOpen] = useState(false);
  const [sidebarOpen, setSidebarOpen] = useState(false);
  const [dismissed, setDismissed] = useState<string | null>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const bottomRef = useRef<HTMLDivElement>(null);
  const nearBottom = useRef(true);

  const snapshot = agent.snapshot;

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const meta = event.metaKey || event.ctrlKey;
      if (!meta) return;
      if (event.key.toLowerCase() === "k") {
        event.preventDefault();
        setModelsOpen(true);
      } else if (event.key.toLowerCase() === "j") {
        event.preventDefault();
        agent.newSession();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [agent]);

  useEffect(() => {
    if (!nearBottom.current) return;
    bottomRef.current?.scrollIntoView({
      behavior: agent.streaming ? "auto" : "smooth",
      block: "end",
    });
  }, [agent.items, agent.streaming, agent.pending]);

  if (agent.loading && !snapshot) return <Boot />;

  if (!snapshot) {
    return (
      <div className="relative grid min-h-dvh place-items-center px-6">
        <div className="haze" />
        <div className="relative z-10 w-full max-w-[480px] rounded-[14px] bg-panel p-7">
          <Brand />
          <h1 className="mt-6 text-[20px] font-medium text-ink">termagent is not answering</h1>
          <p className="mt-2 text-[13px] leading-6 text-dim">
            {agent.banner ?? "The local server stopped. Restart it and try again."}
          </p>
          <Button
            onClick={() => void agent.refresh()}
            className="mt-4 h-9 rounded-md bg-brand px-3 text-[12.5px] text-white hover:bg-brand/90"
          >
            <ArrowClockwise size={14} weight="bold" /> Retry
          </Button>
        </div>
      </div>
    );
  }

  if (!snapshot.configured || onboarding) {
    return (
      <Onboarding
        snapshot={snapshot}
        initialProvider={onboardProvider}
        onComplete={async (input) => {
          await agent.onboard(input);
          setOnboarding(false);
          setOnboardProvider(undefined);
        }}
        onClose={
          snapshot.configured
            ? () => {
                setOnboarding(false);
                setOnboardProvider(undefined);
              }
            : undefined
        }
        onRefreshRegistry={agent.refreshRegistry}
      />
    );
  }

  const title = snapshot.session?.title ?? "New session";
  const modelName = snapshot.modelName ?? snapshot.model;
  const cwd = snapshot.session?.cwd ?? "";

  return (
    <MotionConfig reducedMotion="user">
      <div className="relative flex min-h-dvh">
        <div className="haze" />

        <div className="relative z-10 hidden h-dvh md:block">
          <Sidebar
            snapshot={snapshot}
            activeId={snapshot.session?.id ?? null}
            onNew={() => agent.newSession()}
            onSelect={agent.loadSession}
            onRename={agent.renameSession}
            onDelete={agent.deleteSession}
            onOpenModels={() => setModelsOpen(true)}
            onOpenOnboarding={() => {
              setOnboardProvider(undefined);
              setOnboarding(true);
            }}
          />
        </div>

        <AnimatePresence>
          {sidebarOpen && (
            <motion.div
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              className="fixed inset-0 z-40 md:hidden"
            >
              <button
                type="button"
                aria-label="Close sessions"
                onClick={() => setSidebarOpen(false)}
                className="absolute inset-0 bg-black/60 backdrop-blur-[2px]"
              />
              <motion.div
                initial={{ x: -24, opacity: 0 }}
                animate={{ x: 0, opacity: 1 }}
                exit={{ x: -24, opacity: 0 }}
                transition={{ duration: 0.2, ease: [0.16, 1, 0.3, 1] }}
                className="absolute inset-y-0 left-0 z-50"
              >
                <Sidebar
                  snapshot={snapshot}
                  activeId={snapshot.session?.id ?? null}
                  onNew={() => {
                    agent.newSession();
                    setSidebarOpen(false);
                  }}
                  onSelect={agent.loadSession}
                  onRename={agent.renameSession}
                  onDelete={agent.deleteSession}
                  onOpenModels={() => {
                    setModelsOpen(true);
                    setSidebarOpen(false);
                  }}
                  onOpenOnboarding={() => {
                    setSidebarOpen(false);
                    setOnboardProvider(undefined);
                    setOnboarding(true);
                  }}
                  onClose={() => setSidebarOpen(false)}
                />
              </motion.div>
            </motion.div>
          )}
        </AnimatePresence>

        <main className="relative z-10 flex h-dvh min-w-0 flex-1 flex-col">
          <TopBar
            snapshot={snapshot}
            connected={agent.connected}
            busy={agent.busy}
            resolvedEffort={agent.resolvedEffort}
            title={title}
            onOpenSidebar={() => setSidebarOpen(true)}
            onOpenModels={() => setModelsOpen(true)}
            onOpenOnboarding={() => {
              setOnboardProvider(undefined);
              setOnboarding(true);
            }}
            onRename={(next) => {
              if (snapshot.session) agent.renameSession(snapshot.session.id, next);
            }}
          />

          {agent.banner && dismissed !== agent.banner && (
            <div className="flex items-start gap-2 border-b border-line bg-danger/10 px-4 py-2.5 text-[12px] text-ink md:px-6">
              <span className="min-w-0 flex-1">{agent.banner}</span>
              <button
                type="button"
                aria-label="Dismiss"
                onClick={() => {
                  setDismissed(agent.banner);
                  agent.dismissBanner();
                }}
                className="text-dim hover:text-ink"
              >
                <X size={13} weight="bold" />
              </button>
            </div>
          )}

          <div
            ref={scrollRef}
            onScroll={(event) => {
              const node = event.currentTarget;
              nearBottom.current =
                node.scrollHeight - node.scrollTop - node.clientHeight < 120;
            }}
            className="min-h-0 flex-1 overflow-y-auto"
          >
            <div className="mx-auto w-full max-w-[880px] px-4 pb-6 pt-6 md:px-6 md:pt-8">
              {agent.items.length === 0 ? (
                <div>
                  <p className="mono text-[10.5px] tracking-[0.04em] text-faint">
                    {cwd || "this workspace"}
                  </p>
                  <h2 className="mt-2 text-[24px] font-medium leading-tight tracking-tight text-ink">
                    What should we build?
                  </h2>
                  <p className="mt-1.5 max-w-[62ch] text-[13.5px] leading-6 text-dim">
                    {modelName} is connected. termagent reads files, edits code and runs commands
                    in this folder. Nothing leaves your machine except the model requests.
                  </p>
                  <Suggestions onPick={agent.send} />
                </div>
              ) : (
                <MessageList items={agent.items} modelName={modelName} streaming={agent.streaming} />
              )}
              <div ref={bottomRef} className="h-px" />
            </div>
          </div>

          {agent.pending && (
            <ApprovalPanel
              approval={agent.pending}
              cwd={cwd}
              onAnswer={(allow) => agent.approve(agent.pending!.id, allow)}
            />
          )}

          <Composer
            snapshot={snapshot}
            busy={agent.busy}
            connected={agent.connected}
            resolvedEffort={agent.resolvedEffort}
            onSend={agent.send}
            onStop={agent.cancel}
            onOpenModels={() => setModelsOpen(true)}
            onEffort={agent.setEffort}
          />
        </main>
      </div>

      <ModelDialog
        open={modelsOpen}
        onOpenChange={setModelsOpen}
        snapshot={snapshot}
        onUse={(provider, model, effort) => agent.setModel(provider, model, effort)}
        onRefreshRegistry={agent.refreshRegistry}
        onSetupProvider={(providerId) => {
          setOnboardProvider(providerId);
          setOnboarding(true);
        }}
      />
    </MotionConfig>
  );
}

export default function App() {
  if (!booted) return <NotServed />;
  return <Gateway />;
}
```

=== FILE: web/src/assets/vite.svg ===
```xml
<svg xmlns="http://www.w3.org/2000/svg" width="77" height="47" fill="none" aria-labelledby="vite-logo-title" viewBox="0 0 77 47"><title id="vite-logo-title">Vite</title><style>.parenthesis{fill:#000}@media (prefers-color-scheme:dark){.parenthesis{fill:#fff}}</style><path fill="#9135ff" d="M40.151 45.71c-.663.844-2.02.374-2.02-.699V34.708a2.26 2.26 0 0 0-2.262-2.262H24.493c-.92 0-1.457-1.04-.92-1.788l7.479-10.471c1.07-1.498 0-3.578-1.842-3.578H15.443c-.92 0-1.456-1.04-.92-1.788l9.696-13.576c.213-.297.556-.474.92-.474h28.894c.92 0 1.456 1.04.92 1.788l-7.48 10.472c-1.07 1.497 0 3.578 1.842 3.578h11.376c.944 0 1.474 1.087.89 1.83L40.153 45.712z"/><mask id="a" width="48" height="47" x="14" y="0" maskUnits="userSpaceOnUse" style="mask-type:alpha"><path fill="#000" d="M40.047 45.71c-.663.843-2.02.374-2.02-.699V34.708a2.26 2.26 0 0 0-2.262-2.262H24.389c-.92 0-1.457-1.04-.92-1.788l7.479-10.472c1.07-1.497 0-3.578-1.842-3.578H15.34c-.92 0-1.456-1.04-.92-1.788l9.696-13.575c.213-.297.556-.474.92-.474H53.93c.92 0 1.456 1.04.92 1.788L47.37 13.03c-1.07 1.498 0 3.578 1.842 3.578h11.376c.944 0 1.474 1.088.89 1.831L40.049 45.712z"/></mask><g mask="url(#a)"><g filter="url(#b)"><ellipse cx="5.508" cy="14.704" fill="#eee6ff" rx="5.508" ry="14.704" transform="rotate(269.814 20.96 11.29)scale(-1 1)"/></g><g filter="url(#c)"><ellipse cx="10.399" cy="29.851" fill="#eee6ff" rx="10.399" ry="29.851" transform="rotate(89.814 -16.902 -8.275)scale(1 -1)"/></g><g filter="url(#d)"><ellipse cx="5.508" cy="30.487" fill="#8900ff" rx="5.508" ry="30.487" transform="rotate(89.814 -19.197 -7.127)scale(1 -1)"/></g><g filter="url(#e)"><ellipse cx="5.508" cy="30.599" fill="#8900ff" rx="5.508" ry="30.599" transform="rotate(89.814 -25.928 4.177)scale(1 -1)"/></g><g filter="url(#f)"><ellipse cx="5.508" cy="30.599" fill="#8900ff" rx="5.508" ry="30.599" transform="rotate(89.814 -25.738 5.52)scale(1 -1)"/></g><g filter="url(#g)"><ellipse cx="14.072" cy="22.078" fill="#eee6ff" rx="14.072" ry="22.078" transform="rotate(93.35 31.245 55.578)scale(-1 1)"/></g><g filter="url(#h)"><ellipse cx="3.47" cy="21.501" fill="#8900ff" rx="3.47" ry="21.501" transform="rotate(89.009 35.419 55.202)scale(-1 1)"/></g><g filter="url(#i)"><ellipse cx="3.47" cy="21.501" fill="#8900ff" rx="3.47" ry="21.501" transform="rotate(89.009 35.419 55.202)scale(-1 1)"/></g><g filter="url(#j)"><ellipse cx="14.592" cy="9.743" fill="#8900ff" rx="4.407" ry="29.108" transform="rotate(39.51 14.592 9.743)"/></g><g filter="url(#k)"><ellipse cx="61.728" cy="-5.321" fill="#8900ff" rx="4.407" ry="29.108" transform="rotate(37.892 61.728 -5.32)"/></g><g filter="url(#l)"><ellipse cx="55.618" cy="7.104" fill="#00c2ff" rx="5.971" ry="9.665" transform="rotate(37.892 55.618 7.104)"/></g><g filter="url(#m)"><ellipse cx="12.326" cy="39.103" fill="#8900ff" rx="4.407" ry="29.108" transform="rotate(37.892 12.326 39.103)"/></g><g filter="url(#n)"><ellipse cx="12.326" cy="39.103" fill="#8900ff" rx="4.407" ry="29.108" transform="rotate(37.892 12.326 39.103)"/></g><g filter="url(#o)"><ellipse cx="49.857" cy="30.678" fill="#8900ff" rx="4.407" ry="29.108" transform="rotate(37.892 49.857 30.678)"/></g><g filter="url(#p)"><ellipse cx="52.623" cy="33.171" fill="#00c2ff" rx="5.971" ry="15.297" transform="rotate(37.892 52.623 33.17)"/></g></g><path d="M6.919 0c-9.198 13.166-9.252 33.575 0 46.789h6.215c-9.25-13.214-9.196-33.623 0-46.789zm62.424 0h-6.215c9.198 13.166 9.252 33.575 0 46.789h6.215c9.25-13.214 9.196-33.623 0-46.789" class="parenthesis"/><defs><filter id="b" width="60.045" height="41.654" x="-5.564" y="16.92" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="7.659"/></filter><filter id="c" width="90.34" height="51.437" x="-40.407" y="-6.762" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="7.659"/></filter><filter id="d" width="79.355" height="29.4" x="-35.435" y="2.801" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="4.596"/></filter><filter id="e" width="79.579" height="29.4" x="-30.84" y="20.8" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="4.596"/></filter><filter id="f" width="79.579" height="29.4" x="-29.307" y="21.949" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="4.596"/></filter><filter id="g" width="74.749" height="58.852" x="29.961" y="-17.13" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="7.659"/></filter><filter id="h" width="61.377" height="25.362" x="37.754" y="3.055" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="4.596"/></filter><filter id="i" width="61.377" height="25.362" x="37.754" y="3.055" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="4.596"/></filter><filter id="j" width="56.045" height="63.649" x="-13.43" y="-22.082" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="4.596"/></filter><filter id="k" width="54.814" height="64.646" x="34.321" y="-37.644" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="4.596"/></filter><filter id="l" width="33.541" height="35.313" x="38.847" y="-10.552" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="4.596"/></filter><filter id="m" width="54.814" height="64.646" x="-15.081" y="6.78" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="4.596"/></filter><filter id="n" width="54.814" height="64.646" x="-15.081" y="6.78" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="4.596"/></filter><filter id="o" width="54.814" height="64.646" x="22.45" y="-1.645" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="4.596"/></filter><filter id="p" width="39.409" height="43.623" x="32.919" y="11.36" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse"><feFlood flood-opacity="0" result="BackgroundImageFix"/><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"/><feGaussianBlur result="effect1_foregroundBlur_2002_17286" stdDeviation="4.596"/></filter></defs></svg>
```

=== FILE: web/src/components/ApprovalPanel.tsx ===
```tsx
import { ApprovalCard } from "@aicss/react/approval-card";
import type { Approval } from "@/lib/termagent";

interface ApprovalPanelProps {
  approval: Approval;
  cwd: string;
  onAnswer: (allow: boolean) => void;
}

export function ApprovalPanel({ approval, cwd, onAnswer }: ApprovalPanelProps) {
  const risk =
    approval.risk === "high"
      ? "High risk"
      : approval.risk === "medium"
        ? "Medium risk"
        : "Low risk";
  const command = approval.summary.replace(
    new RegExp(`^${approval.tool}:\\s*`),
    "",
  );
  return (
    <div className="mx-auto w-full max-w-[880px] px-3 pt-2 md:px-6">
      <div className="mb-2 flex items-center gap-2">
        <span
          className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
            approval.risk === "high"
              ? "bg-danger/12 text-danger"
              : approval.risk === "medium"
                ? "bg-warn/12 text-warn"
                : "bg-white/[0.06] text-dim"
          }`}
        >
          {risk}
        </span>
        <span className="mono text-[10.5px] text-faint">
          {approval.tool} needs your approval
        </span>
      </div>
      <ApprovalCard
        variant="command"
        title={`Run ${approval.tool}?`}
        command={command}
        cwd={cwd}
        approveLabel="Run"
        rejectLabel="Deny"
        onApprove={() => onAnswer(true)}
        onReject={() => onAnswer(false)}
      />
    </div>
  );
}
```

=== FILE: web/src/components/Brand.tsx ===
```tsx
import { TerminalWindow } from "@phosphor-icons/react";

export function Brand({ compact = false }: { compact?: boolean }) {
  return (
    <div className="flex items-center gap-2.5">
      <span className="grid size-8 place-items-center rounded-md bg-brand text-white">
        <TerminalWindow size={17} weight="bold" aria-hidden />
      </span>
      <span className="flex items-baseline gap-2">
        <span className="text-[15px] font-semibold tracking-tight text-ink">termagent</span>
        {!compact && (
          <span className="mono text-[10px] uppercase tracking-[0.12em] text-faint">2.0</span>
        )}
      </span>
    </div>
  );
}
```

=== FILE: web/src/components/Composer.tsx ===
```tsx
import { useEffect, useRef, useState } from "react";
import { ArrowUp, Cpu, Square } from "@phosphor-icons/react";
import { Button } from "@/components/ui/button";
import { effortLabel, type Effort, type Snapshot } from "@/lib/termagent";

interface ComposerProps {
  snapshot: Snapshot;
  busy: boolean;
  connected: boolean;
  resolvedEffort: Effort | null;
  onSend: (text: string) => void;
  onStop: () => void;
  onOpenModels: () => void;
  onEffort: (effort: Effort) => void;
}

export function Composer({
  snapshot,
  busy,
  connected,
  resolvedEffort,
  onSend,
  onStop,
  onOpenModels,
  onEffort,
}: ComposerProps) {
  const [value, setValue] = useState("");
  const area = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    const node = area.current;
    if (!node) return;
    node.style.height = "0px";
    node.style.height = `${Math.min(node.scrollHeight, 208)}px`;
  }, [value]);

  useEffect(() => {
    if (!busy) area.current?.focus();
  }, [busy]);

  const submit = () => {
    if (!value.trim() || busy || !connected) return;
    onSend(value);
    setValue("");
  };

  const modelLabel = snapshot.modelName ?? snapshot.model;
  const effortText =
    snapshot.effort === "auto"
      ? resolvedEffort && resolvedEffort !== "auto"
        ? `Auto → ${effortLabel(resolvedEffort)}`
        : "Auto"
      : effortLabel(snapshot.effort);

  const nextEffort = (): Effort => {
    const order: Effort[] = ["auto", "low", "medium", "high", "max"];
    const index = order.indexOf(snapshot.effort);
    return order[(index + 1) % order.length];
  };

  return (
    <div className="mx-auto w-full max-w-[880px] px-3 pb-4 pt-2 md:px-6 md:pb-6">
      <div className="rounded-[12px] bg-panel transition-colors focus-within:bg-panel-2">
        <textarea
          ref={area}
          rows={1}
          value={value}
          onChange={(event) => setValue(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.shiftKey) {
              if (event.nativeEvent.isComposing) return;
              event.preventDefault();
              submit();
            }
          }}
          placeholder={
            connected
              ? "Ask termagent to read, edit or run"
              : "Reconnecting to termagent…"
          }
          aria-label="Message termagent"
          disabled={!connected}
          className="block w-full resize-none bg-transparent px-4 pt-3.5 text-[14.5px] leading-6 text-ink outline-none placeholder:text-faint disabled:opacity-60"
        />
        <div className="flex items-center gap-1.5 px-2.5 pb-2.5 pt-1">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={onOpenModels}
            className="mono h-7 max-w-[46%] gap-1.5 rounded-[6px] px-2 text-[11.5px] font-normal text-dim hover:text-ink"
            title="Model picker"
          >
            <Cpu size={13} weight="bold" />
            <span className="truncate">{modelLabel}</span>
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() => onEffort(nextEffort())}
            className="h-7 rounded-[6px] px-2 text-[11.5px] font-normal text-dim hover:text-ink"
            title="Cycle reasoning effort"
          >
            {effortText}
          </Button>
          <span className="ml-auto mono hidden text-[10.5px] text-faint sm:block">
            {snapshot.totals.input + snapshot.totals.output > 0
              ? `${snapshot.totals.input.toLocaleString()} in / ${snapshot.totals.output.toLocaleString()} out`
              : "local only"}
          </span>
          {busy ? (
            <Button
              type="button"
              size="icon"
              onClick={onStop}
              aria-label="Stop the turn"
              className="ml-1 size-8 rounded-[6px] bg-white/10 text-ink hover:bg-white/15"
            >
              <Square size={12} weight="fill" />
            </Button>
          ) : (
            <Button
              type="button"
              size="icon"
              onClick={submit}
              disabled={!value.trim() || !connected}
              aria-label="Send"
              className="ml-1 size-8 rounded-[6px] bg-brand text-white transition-transform hover:bg-brand/90 active:scale-[0.96] disabled:bg-white/10 disabled:text-faint"
            >
              <ArrowUp size={14} weight="bold" />
            </Button>
          )}
        </div>
      </div>
      <div className="mt-2 flex items-center justify-between px-1">
        <p className="text-[10.5px] text-faint">
          Enter to send · Shift+Enter for a new line · ⌘K models
        </p>
        <p className="mono hidden text-[10px] text-faint sm:block">
          {connected ? `127.0.0.1:${window.__TERMAGENT__?.port ?? 6033}` : "offline"}
        </p>
      </div>
    </div>
  );
}
```

=== FILE: web/src/components/EffortPicker.tsx ===
```tsx
import { EFFORTS, type Effort, type ModelInfo } from "@/lib/termagent";

interface EffortPickerProps {
  value: Effort;
  model?: ModelInfo | null;
  onChange: (effort: Effort) => void;
  disabled?: boolean;
  resolved?: Effort | null;
}

export function EffortPicker({ value, model, onChange, disabled, resolved }: EffortPickerProps) {
  const allowed = new Set((model?.efforts ?? []).map((e) => e.toLowerCase()));
  const reasoning = model?.reasoning ?? true;

  return (
    <div className="space-y-1.5">
      <div
        className="inline-flex rounded-md bg-white/[0.04] p-0.5"
        role="group"
        aria-label="Reasoning effort"
      >
        {EFFORTS.map((effort) => {
          const needsModel = effort !== "auto";
          const isDisabled =
            disabled || (needsModel && (!reasoning || !allowed.has(effort)));
          const active = effort === value;
          return (
            <button
              key={effort}
              type="button"
              disabled={isDisabled}
              aria-pressed={active}
              title={
                effort === "auto"
                  ? "termagent picks the level per message"
                  : isDisabled
                    ? "this model does not expose that level"
                    : undefined
              }
              onClick={() => onChange(effort)}
              className={`rounded-[6px] px-2.5 py-1 text-[11.5px] font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-35 ${
                active
                  ? "bg-white/[0.09] text-ink"
                  : "text-dim hover:text-ink hover:bg-white/[0.04]"
              }`}
            >
              {effort === "auto" ? "Auto" : effort.charAt(0).toUpperCase() + effort.slice(1)}
            </button>
          );
        })}
      </div>
      <p className="text-[11px] leading-4 text-faint">
        {value === "auto"
          ? `Auto picks low, medium or high per message${resolved ? ` (now ${resolved})` : ""}.`
          : "Sent with every request. Higher levels cost more tokens."}
      </p>
    </div>
  );
}
```

=== FILE: web/src/components/Markdown.tsx ===
````tsx
import type { ReactNode } from "react";
import { CodeBlock } from "@aicss/react/code-block";

type Part =
  | { type: "text"; text: string }
  | { type: "code"; lang: string; code: string };

function parse(text: string): Part[] {
  const parts: Part[] = [];
  const fence = /```([\w+#.-]*)\n([\s\S]*?)```/g;
  let last = 0;
  let match: RegExpExecArray | null;
  while ((match = fence.exec(text)) !== null) {
    if (match.index > last) {
      parts.push({ type: "text", text: text.slice(last, match.index) });
    }
    parts.push({ type: "code", lang: match[1] || "text", code: match[2].replace(/\n$/, "") });
    last = match.index + match[0].length;
  }
  if (last < text.length) {
    parts.push({ type: "text", text: text.slice(last) });
  }
  return parts;
}

function inline(text: string): ReactNode[] {
  const nodes: ReactNode[] = [];
  const pattern = /(`[^`\n]+`|\*\*[^*\n]+\*\*)/g;
  let last = 0;
  let key = 0;
  let match: RegExpExecArray | null;
  while ((match = pattern.exec(text)) !== null) {
    if (match.index > last) nodes.push(text.slice(last, match.index));
    const token = match[0];
    if (token.startsWith("`")) {
      nodes.push(
        <code
          key={`c${key++}`}
          className="mono rounded bg-white/[0.06] px-1.5 py-0.5 text-[0.92em] text-ink"
        >
          {token.slice(1, -1)}
        </code>,
      );
    } else {
      nodes.push(
        <strong key={`b${key++}`} className="font-semibold text-ink">
          {token.slice(2, -2)}
        </strong>,
      );
    }
    last = match.index + token.length;
  }
  if (last < text.length) nodes.push(text.slice(last));
  return nodes;
}

export function Markdown({ text }: { text: string }) {
  const parts = parse(text);
  return (
    <div className="space-y-3">
      {parts.map((part, index) =>
        part.type === "code" ? (
          <div key={index} className="overflow-hidden rounded-md border border-line/60">
            <CodeBlock lang={part.lang} code={part.code} />
          </div>
        ) : (
          part.text.trim() && (
            <p
              key={index}
              className="whitespace-pre-wrap text-[14.5px] leading-[1.72] text-ink/95"
            >
              {inline(part.text.trim())}
            </p>
          )
        ),
      )}
    </div>
  );
}
````

=== FILE: web/src/components/MessageList.tsx ===
```tsx
import type { ReactNode } from "react";
import { motion } from "motion/react";
import { WarningCircle } from "@phosphor-icons/react";
import { ThinkingState } from "@aicss/react/thinking-state";
import type { Item } from "@/lib/termagent";
import { Markdown } from "@/components/Markdown";
import { ReasoningBlock } from "@/components/ReasoningBlock";
import { ToolCard } from "@/components/ToolCard";

interface MessageListProps {
  items: Item[];
  modelName: string;
  streaming: boolean;
}

function Label({ children }: { children: ReactNode }) {
  return (
    <div className="mono mb-1.5 text-[10px] uppercase tracking-[0.14em] text-faint">
      {children}
    </div>
  );
}

export function MessageList({ items, modelName, streaming }: MessageListProps) {
  return (
    <div className="space-y-5">
      {items.map((item, index) => {
        const last = index === items.length - 1;
        const enter = {
          initial: { opacity: 0, y: 6 },
          animate: { opacity: 1, y: 0 },
          transition: { duration: 0.2, ease: [0.16, 1, 0.3, 1] as const },
        };

        if (item.kind === "user") {
          return (
            <motion.div key={item.id} {...enter} className="pt-2">
              <Label>You</Label>
              <p className="whitespace-pre-wrap text-[14.5px] leading-[1.65] text-ink">
                {item.text}
              </p>
            </motion.div>
          );
        }

        if (item.kind === "assistant") {
          return (
            <motion.div key={item.id} {...enter}>
              <Label>{modelName}</Label>
              <Markdown text={item.text} />
              {item.streaming && last && streaming && (
                <span className="ml-0.5 inline-block h-[1.05em] w-[7px] translate-y-[2px] animate-pulse bg-brand" />
              )}
            </motion.div>
          );
        }

        if (item.kind === "reasoning") {
          return (
            <motion.div key={item.id} {...enter}>
              <ReasoningBlock text={item.text} live={item.live} />
            </motion.div>
          );
        }

        if (item.kind === "tool") {
          return (
            <motion.div key={item.id} {...enter}>
              <ToolCard item={item} />
            </motion.div>
          );
        }

        if (item.kind === "error") {
          return (
            <motion.div
              key={item.id}
              {...enter}
              className="flex items-start gap-2.5 rounded-md bg-danger/10 px-3.5 py-3"
            >
              <WarningCircle size={15} weight="bold" className="mt-0.5 shrink-0 text-danger" />
              <p className="text-[13px] leading-5 text-ink/90">{item.text}</p>
            </motion.div>
          );
        }

        return (
          <motion.p key={item.id} {...enter} className="mono text-[11.5px] leading-5 text-faint">
            {item.text}
          </motion.p>
        );
      })}
      {streaming && items[items.length - 1]?.kind === "user" && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          className="flex items-center gap-2"
        >
          <ThinkingState />
        </motion.div>
      )}
    </div>
  );
}
```

=== FILE: web/src/components/ModelDialog.tsx ===
```tsx
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ArrowClockwise,
  Check,
  CircleNotch,
  MagnifyingGlass,
  Plus,
} from "@phosphor-icons/react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { EffortPicker } from "@/components/EffortPicker";
import { compact, price, orderProviders, type Effort, type ModelInfo, type Snapshot } from "@/lib/termagent";
import { api } from "@/lib/termagent";

interface ModelDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  snapshot: Snapshot;
  onUse: (provider: string, model: string, effort: Effort) => void;
  onRefreshRegistry: () => Promise<void>;
  onSetupProvider: (providerId: string) => void;
}

export function ModelDialog({
  open,
  onOpenChange,
  snapshot,
  onUse,
  onRefreshRegistry,
  onSetupProvider,
}: ModelDialogProps) {
  const [providerId, setProviderId] = useState(snapshot.provider);
  const [providerQuery, setProviderQuery] = useState("");
  const [modelQuery, setModelQuery] = useState("");
  const [models, setModels] = useState<Record<string, ModelInfo[]>>({});
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [draft, setDraft] = useState<string | null>(snapshot.model);
  const [effort, setEffort] = useState<Effort>(snapshot.effort);
  const [refreshing, setRefreshing] = useState(false);
  const [mobilePane, setMobilePane] = useState<"providers" | "models">("models");

  useEffect(() => {
    if (!open) return;
    setProviderId(snapshot.provider);
    setDraft(snapshot.model);
    setEffort(snapshot.effort);
    setModelQuery("");
    setProviderQuery("");
    setError(null);
    setMobilePane("models");
  }, [open, snapshot.provider, snapshot.model, snapshot.effort]);

  const load = useCallback(async (id: string) => {
    setLoading(true);
    setError(null);
    try {
      const data = await api<{ models: ModelInfo[] }>(
        `/api/models?provider=${encodeURIComponent(id)}`,
      );
      setModels((prev) => ({ ...prev, [id]: data.models }));
    } catch (err) {
      setError(err instanceof Error ? err.message : "could not load models");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open || !providerId) return;
    if (!models[providerId]) void load(providerId);
  }, [open, providerId, models, load]);

  const providers = useMemo(() => {
    const needle = providerQuery.trim().toLowerCase();
    const ordered = orderProviders(snapshot.providers, snapshot.provider);
    if (!needle) return ordered;
    return ordered.filter((provider) =>
      `${provider.name} ${provider.id}`.toLowerCase().includes(needle),
    );
  }, [providerQuery, snapshot.providers, snapshot.provider]);

  const provider = snapshot.providers.find((p) => p.id === providerId);
  const providerModels = useMemo(() => models[providerId] ?? [], [models, providerId]);
  const filteredModels = useMemo(() => {
    const needle = modelQuery.trim().toLowerCase();
    if (!needle) return providerModels;
    return providerModels.filter((model) =>
      `${model.name} ${model.id}`.toLowerCase().includes(needle),
    );
  }, [modelQuery, providerModels]);

  const draftModel = providerModels.find((model) => model.id === draft) ?? null;

  const apply = () => {
    if (!draft || !providerId) return;
    onUse(providerId, draft, effort);
    onOpenChange(false);
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="flex h-[min(640px,88vh)] w-[min(980px,calc(100vw-2rem))] max-w-[980px] flex-col gap-0 overflow-hidden p-0 sm:max-w-[980px]">
        <DialogHeader className="flex-row items-center justify-between gap-4 space-y-0 border-b border-line px-5 py-4">
          <div>
            <DialogTitle className="text-[15px]">Models</DialogTitle>
            <DialogDescription className="mono mt-0.5 text-[10.5px] text-faint">
              {snapshot.registry.providers}{" "}
              {snapshot.registry.providers === 1 ? "provider" : "providers"} ·{" "}
              {snapshot.registry.models.toLocaleString()} models · {snapshot.registry.source}
            </DialogDescription>
          </div>
          <div className="flex items-center gap-2">
            <Button
              variant="ghost"
              size="sm"
              className="h-7 gap-1.5 rounded-[6px] px-2 text-[11.5px] text-dim hover:text-ink"
              onClick={() => {
                setRefreshing(true);
                onRefreshRegistry()
                  .then(() => setModels({}))
                  .catch((err: unknown) =>
                    setError(err instanceof Error ? err.message : "refresh failed"),
                  )
                  .finally(() => setRefreshing(false));
              }}
              disabled={refreshing}
            >
              {refreshing ? (
                <CircleNotch size={13} weight="bold" className="animate-spin" />
              ) : (
                <ArrowClockwise size={13} weight="bold" />
              )}
              Refresh
            </Button>
          </div>
        </DialogHeader>

        {error && (
          <div className="border-b border-line bg-danger/10 px-5 py-2 text-[12px] text-danger">
            {error}
          </div>
        )}

        <div className="flex gap-1 border-b border-line px-3 py-2 md:hidden">
          {(["providers", "models"] as const).map((pane) => (
            <button
              key={pane}
              type="button"
              onClick={() => setMobilePane(pane)}
              aria-pressed={mobilePane === pane}
              className={`rounded-[6px] px-3 py-1.5 text-[11.5px] font-medium capitalize transition-colors ${
                mobilePane === pane ? "bg-white/[0.08] text-ink" : "text-dim hover:text-ink"
              }`}
            >
              {pane}
            </button>
          ))}
        </div>
        <div className="grid min-h-0 flex-1 grid-cols-1 md:grid-cols-[310px_1fr]">
          <div
            className={`min-h-0 flex-col border-b border-line md:flex md:border-b-0 md:border-r ${
              mobilePane === "providers" ? "flex" : "hidden"
            }`}
          >
            <div className="relative px-3 py-3">
              <MagnifyingGlass
                size={14}
                weight="bold"
                className="pointer-events-none absolute left-6 top-1/2 -translate-y-1/2 text-faint"
              />
              <Input
                value={providerQuery}
                onChange={(event) => setProviderQuery(event.target.value)}
                placeholder="Filter providers"
                aria-label="Filter providers"
                className="h-8 border-0 bg-white/[0.04] pl-8 text-[12px] focus-visible:ring-2 focus-visible:ring-brand/60"
              />
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
              {providers.map((entry) => {
                const active = entry.id === providerId;
                return (
                  <button
                    key={entry.id}
                    type="button"
                    onClick={() => {
                      setProviderId(entry.id);
                      setDraft(null);
                      setModelQuery("");
                      setEffort("auto");
                      setMobilePane("models");
                    }}
                    className={`mb-0.5 flex w-full items-center gap-2 rounded-md px-2.5 py-2 text-left transition-colors ${
                      active ? "bg-white/[0.07]" : "hover:bg-white/[0.04]"
                    }`}
                  >
                    <span className="min-w-0 flex-1">
                      <span className="flex items-center gap-1.5">
                        <span className="truncate text-[12.5px] font-medium text-ink">
                          {entry.name}
                        </span>
                        {entry.envSet && (
                          <span
                            className="size-1.5 shrink-0 rounded-full bg-ok"
                            title="key found in your environment"
                          />
                        )}
                        {entry.local ? (
                          <span className="mono shrink-0 text-[9px] text-faint">local</span>
                        ) : (
                          entry.keySet &&
                          !entry.envSet && (
                            <Check size={11} weight="bold" className="shrink-0 text-ok" />
                          )
                        )}
                      </span>
                      <span className="mono block truncate text-[10px] text-faint">
                        {entry.id} · {entry.models} models
                      </span>
                    </span>
                  </button>
                );
              })}
              {providers.length === 0 && (
                <p className="px-2 py-6 text-center text-[11.5px] text-faint">
                  No provider matches that filter.
                </p>
              )}
            </div>
          </div>

          <div
            className={`min-h-0 flex-col md:flex ${
              mobilePane === "models" ? "flex" : "hidden"
            }`}
          >
            <div className="flex items-center gap-2 border-b border-line px-3 py-3">
              <div className="relative min-w-0 flex-1">
                <MagnifyingGlass
                  size={14}
                  weight="bold"
                  className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-faint"
                />
                <Input
                  value={modelQuery}
                  onChange={(event) => setModelQuery(event.target.value)}
                  placeholder={provider ? `Search ${provider.name} models` : "Search models"}
                  aria-label="Search models"
                  className="h-8 border-0 bg-white/[0.04] pl-8 text-[12px] focus-visible:ring-2 focus-visible:ring-brand/60"
                />
              </div>
              <span className="mono shrink-0 text-[10px] text-faint">
                {filteredModels.length} shown
              </span>
            </div>

            {provider && !provider.keySet && !provider.local && (
              <div className="flex items-center gap-2 border-b border-line bg-white/[0.02] px-4 py-2">
                <p className="text-[11.5px] text-dim">
                  No key for {provider.name} yet.
                </p>
                <Button
                  variant="ghost"
                  size="sm"
                  className="h-6 gap-1 rounded-[5px] px-1.5 text-[11px] text-brand hover:text-brand"
                  onClick={() => {
                    onOpenChange(false);
                    onSetupProvider(provider.id);
                  }}
                >
                  <Plus size={11} weight="bold" /> Add a key
                </Button>
              </div>
            )}

            <div className="min-h-0 flex-1 overflow-y-auto p-2">
              {loading && providerModels.length === 0 && (
                <div className="space-y-2 p-2">
                  {Array.from({ length: 8 }).map((_, index) => (
                    <div
                      key={index}
                      className="h-11 animate-pulse rounded-md bg-white/[0.03]"
                    />
                  ))}
                </div>
              )}
              {!loading && filteredModels.length === 0 && (
                <p className="px-2 py-8 text-center text-[12px] text-faint">
                  {modelQuery ? "No model matches that search." : "No tool-capable models for this provider."}
                </p>
              )}
              {filteredModels.map((model) => {
                const selected = draft === model.id;
                return (
                  <button
                    key={model.id}
                    type="button"
                    onClick={() => {
                      setDraft(model.id);
                      if (!model.reasoning || model.efforts.length === 0) setEffort("auto");
                    }}
                    className={`model-row mb-0.5 flex w-full items-center gap-3 rounded-md px-3 py-2.5 text-left transition-colors ${
                      selected ? "bg-brand-soft ring-1 ring-brand/40" : "hover:bg-white/[0.04]"
                    }`}
                  >
                    <span className="min-w-0 flex-1">
                      <span className="flex items-center gap-1.5">
                        <span className="truncate text-[12.5px] font-medium text-ink">
                          {model.name}
                        </span>
                        {model.reasoning && (
                          <span className="shrink-0 rounded-full border border-brand/35 px-1.5 py-px text-[9px] font-medium text-brand">
                            reasoning
                          </span>
                        )}
                      </span>
                      <span className="mono mt-0.5 flex flex-wrap items-center gap-x-2 text-[10px] text-faint">
                        <span className="truncate">{model.id}</span>
                        {model.context > 0 && <span>{compact(model.context)} ctx</span>}
                        <span>{price(model)}</span>
                      </span>
                    </span>
                    {selected && <Check size={14} weight="bold" className="shrink-0 text-brand" />}
                  </button>
                );
              })}
            </div>
          </div>
        </div>

        <div className="flex flex-col gap-3 border-t border-line px-5 py-3.5 md:flex-row md:items-end md:justify-between">
          <div className="min-w-0">
            <p className="mono truncate text-[11px] text-dim">
              {draftModel ? draftModel.name : "Pick a model"}
              {draftModel && draftModel.context > 0 ? ` · ${compact(draftModel.context)} ctx` : ""}
            </p>
            <div className="mt-2">
              <EffortPicker
                value={effort}
                model={draftModel}
                onChange={setEffort}
                disabled={!draftModel}
              />
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <Button
              variant="ghost"
              size="sm"
              className="h-8 rounded-[6px] px-3 text-[12px]"
              onClick={() => onOpenChange(false)}
            >
              Cancel
            </Button>
            <Button
              size="sm"
              disabled={!draftModel || Boolean(provider && !provider.keySet && !provider.local)}
              title={
                provider && !provider.keySet && !provider.local
                  ? "Add a key for this provider first"
                  : undefined
              }
              onClick={apply}
              className="h-8 rounded-[6px] bg-brand px-3 text-[12px] font-medium text-white hover:bg-brand/90"
            >
              Use model
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
```

=== FILE: web/src/components/Onboarding.tsx ===
```tsx
import { useCallback, useEffect, useMemo, useState } from "react";
import { motion } from "motion/react";
import {
  ArrowClockwise,
  CaretDown,
  CircleNotch,
  Check,
  Key,
  Play,
} from "@phosphor-icons/react";
import { Brand } from "@/components/Brand";
import { EffortPicker } from "@/components/EffortPicker";
import { Picker, type PickerItem } from "@/components/Picker";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  api,
  compact,
  orderProviders,
  POPULAR,
  type Effort,
  type ModelInfo,
  type Snapshot,
} from "@/lib/termagent";

interface OnboardingProps {
  snapshot: Snapshot;
  initialProvider?: string;
  onComplete: (input: {
    provider: string;
    model: string;
    api_key: string;
    effort: Effort;
  }) => Promise<void>;
  onClose?: () => void;
  onRefreshRegistry: () => Promise<void>;
}

function defaultProvider(snapshot: Snapshot, initial?: string): string {
  if (initial) return initial;
  if (snapshot.provider) return snapshot.provider;
  const ordered = orderProviders(snapshot.providers, initial);
  const find = (id: string) => snapshot.providers.find((entry) => entry.id === id);
  for (const id of POPULAR) {
    const provider = find(id);
    if (provider?.envSet) return id;
  }
  for (const id of POPULAR) {
    const provider = find(id);
    if (provider?.keySet) return id;
  }
  const withCredential = ordered.find((entry) => entry.envSet || entry.keySet);
  if (withCredential) return withCredential.id;
  for (const id of POPULAR) {
    if (find(id)) return id;
  }
  return ordered[0]?.id ?? "";
}

export function Onboarding({
  snapshot,
  initialProvider,
  onComplete,
  onClose,
  onRefreshRegistry,
}: OnboardingProps) {
  const [providerId, setProviderId] = useState(() => defaultProvider(snapshot, initialProvider));
  const [key, setKey] = useState("");
  const [modelId, setModelId] = useState<string | null>(null);
  const [effort, setEffort] = useState<Effort>(snapshot.effort ?? "auto");
  const [models, setModels] = useState<Record<string, ModelInfo[]>>({});
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [providerPicker, setProviderPicker] = useState(false);
  const [modelPicker, setModelPicker] = useState(false);
  const [refreshing, setRefreshing] = useState(false);

  const provider = snapshot.providers.find((entry) => entry.id === providerId);
  const providerModels = useMemo(() => models[providerId] ?? [], [models, providerId]);

  const load = useCallback(async (id: string) => {
    setLoading(true);
    setError(null);
    try {
      const data = await api<{ models: ModelInfo[] }>(
        `/api/models?provider=${encodeURIComponent(id)}`,
      );
      setModels((prev) => ({ ...prev, [id]: data.models }));
    } catch (err) {
      setError(err instanceof Error ? err.message : "could not load models");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!providerId) return;
    if (!models[providerId]) void load(providerId);
  }, [providerId, models, load]);

  useEffect(() => {
    if (modelId && providerModels.some((model) => model.id === modelId)) return;
    if (snapshot.provider === providerId && providerModels.some((m) => m.id === snapshot.model)) {
      setModelId(snapshot.model);
    } else {
      setModelId(providerModels[0]?.id ?? null);
    }
  }, [providerModels, providerId, snapshot.provider, snapshot.model, modelId]);

  const model = providerModels.find((entry) => entry.id === modelId) ?? null;

  const providerItems: PickerItem[] = useMemo(
    () =>
      orderProviders(snapshot.providers, providerId).map((entry) => ({
        id: entry.id,
        name: entry.name,
        subtitle: entry.protocol === entry.id ? entry.id : `${entry.id} · ${entry.protocol}`,
        meta: (
          <span className="flex shrink-0 items-center gap-1.5">
            {entry.envSet && (
              <span className="mono text-[9.5px] text-ok" title="key found in your environment">
                env
              </span>
            )}
            {entry.keySet && <Check size={12} weight="bold" className="text-ok" />}
            <span className="mono text-[10px] text-faint">{entry.models}</span>
          </span>
        ),
      })),
    [snapshot.providers, providerId],
  );

  const modelItems: PickerItem[] = useMemo(
    () =>
      providerModels.map((entry) => ({
        id: entry.id,
        name: entry.name,
        subtitle: entry.id,
        meta: (
          <span className="flex shrink-0 items-center gap-2">
            {entry.reasoning && (
              <span className="rounded-full border border-brand/35 px-1.5 py-px text-[9px] text-brand">
                reasoning
              </span>
            )}
            <span className="mono text-[9.5px] text-faint">
              {entry.context > 0 ? compact(entry.context) : ""}
            </span>
          </span>
        ),
      })),
    [providerModels],
  );

  const keyOptional = Boolean(provider?.keySet || provider?.envSet || provider?.local);
  const canStart =
    Boolean(provider && model && !busy) &&
    (key.trim().length > 0 || keyOptional);

  const submit = async () => {
    if (!provider || !model) return;
    setBusy(true);
    setError(null);
    try {
      await onComplete({
        provider: provider.id,
        model: model.id,
        api_key: key.trim(),
        effort,
      });
    } catch (err) {
      setError(err instanceof Error ? err.message : "could not save the provider");
      setBusy(false);
    }
  };

  return (
    <div className="relative flex min-h-dvh items-center justify-center px-4 py-10">
      <div className="haze" />
      <motion.div
        initial={{ opacity: 0, y: 14 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.35, ease: [0.16, 1, 0.3, 1] }}
        className="relative z-10 w-full max-w-[600px] rounded-[14px] bg-panel p-6 shadow-[0_24px_80px_-32px_rgba(0,0,0,0.9)] md:p-8"
      >
        <div className="flex items-start justify-between">
          <Brand />
          {onClose && (
            <Button
              variant="ghost"
              size="sm"
              onClick={onClose}
              className="h-7 rounded-[6px] px-2 text-[11.5px] text-dim hover:text-ink"
            >
              Close
            </Button>
          )}
        </div>

        <div className="mt-7">
          <div className="mb-2 flex items-center gap-2">
            <span className="rounded-full bg-brand-soft px-2 py-0.5 text-[10px] font-medium text-brand">
              first run
            </span>
            <span className="mono text-[10px] uppercase tracking-[0.14em] text-faint">
              {snapshot.registry.providers} providers
            </span>
          </div>
          <h1 className="text-[26px] font-medium leading-tight tracking-tight text-ink">
            Connect a model
          </h1>
          <p className="mt-1.5 text-[13.5px] leading-6 text-dim">
            Pick any provider from models.dev. termagent uses it to read, edit and run code in
            this workspace.
          </p>
        </div>

        <div className="mt-6 space-y-4">
          <div>
            <label className="mb-1.5 block text-[11.5px] font-medium text-dim" htmlFor="provider">
              Provider
            </label>
            <button
              id="provider"
              type="button"
              onClick={() => setProviderPicker(true)}
              className="flex h-10 w-full items-center gap-3 rounded-md bg-white/[0.04] px-3 text-left transition-colors hover:bg-white/[0.06]"
            >
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[13px] text-ink">
                  {provider?.name ?? "Choose a provider"}
                </span>
                <span className="mono block truncate text-[10px] text-faint">
                  {provider ? `${provider.id} · ${provider.models} models` : "309 providers from models.dev"}
                </span>
              </span>
              {provider?.local ? (
                <span className="rounded-full bg-white/[0.06] px-2 py-0.5 text-[9.5px] text-dim">local</span>
              ) : provider?.envSet ? (
                <span className="rounded-full bg-ok/10 px-2 py-0.5 text-[9.5px] text-ok">env key</span>
              ) : provider?.keySet ? (
                <span className="rounded-full bg-white/[0.06] px-2 py-0.5 text-[9.5px] text-dim">key saved</span>
              ) : null}
              <CaretDown size={13} weight="bold" className="shrink-0 text-faint" />
            </button>
          </div>

          <div>
            <div className="mb-1.5 flex items-center justify-between">
              <label className="text-[11.5px] font-medium text-dim" htmlFor="api-key">
                API key
              </label>
              <span className="mono text-[10px] text-faint">
                {provider?.env?.[0] ?? "stored locally"}
              </span>
            </div>
            <div className="relative">
              <Key
                size={14}
                weight="bold"
                className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-faint"
              />
              <Input
                id="api-key"
                type="password"
                autoComplete="off"
                spellCheck={false}
                value={key}
                onChange={(event) => setKey(event.target.value)}
                placeholder={
                  provider?.local
                    ? "Local endpoint, no key needed"
                    : provider?.keySet
                      ? "Paste a new key to replace the saved one"
                      : provider?.envSet
                        ? "Leave empty to use the environment key"
                        : `Paste your ${provider?.name ?? ""} key`
                }
                className="h-10 rounded-md border-0 bg-white/[0.04] pl-9 text-[13px] focus-visible:ring-2 focus-visible:ring-brand/60"
              />
            </div>
            <p className="mt-1.5 text-[10.5px] leading-4 text-faint">
              {provider?.local
                ? "Talks to a server on this machine. No key is stored."
                : provider?.envSet
                  ? `${provider.env[0]} is set in your environment. A saved key overrides it.`
                  : provider?.keySet
                    ? "A key is saved. Pasting a new one replaces it."
                    : "Written 0600 to the termagent config on this machine. Never sent anywhere else."}
            </p>
          </div>

          <div>
            <label className="mb-1.5 block text-[11.5px] font-medium text-dim" htmlFor="model">
              Model
            </label>
            <button
              id="model"
              type="button"
              onClick={() => setModelPicker(true)}
              disabled={!provider}
              className="flex h-10 w-full items-center gap-3 rounded-md bg-white/[0.04] px-3 text-left transition-colors hover:bg-white/[0.06] disabled:opacity-50"
            >
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[13px] text-ink">
                  {model?.name ?? (loading ? "Loading models…" : "Choose a model")}
                </span>
                <span className="mono block truncate text-[10px] text-faint">
                  {model
                    ? `${model.id}${model.context ? ` · ${compact(model.context)} ctx` : ""}`
                    : "tool-capable models only"}
                </span>
              </span>
              {model?.reasoning && (
                <span className="hidden rounded-full border border-brand/35 px-1.5 py-px text-[9px] text-brand sm:block">
                  reasoning
                </span>
              )}
              <CaretDown size={13} weight="bold" className="shrink-0 text-faint" />
            </button>
          </div>

          <div>
            <p className="mb-1.5 text-[11.5px] font-medium text-dim">Reasoning effort</p>
            <EffortPicker value={effort} model={model ?? undefined} onChange={setEffort} />
          </div>

          {error && (
            <div className="rounded-md bg-danger/10 px-3 py-2 text-[12px] leading-5 text-danger">
              {error}
            </div>
          )}

          <Button
            type="button"
            onClick={submit}
            disabled={!canStart}
            className="h-10 w-full rounded-md bg-brand text-[13px] font-medium text-white hover:bg-brand/90 disabled:bg-white/[0.08] disabled:text-dim"
          >
            {busy ? (
              <CircleNotch size={15} weight="bold" className="animate-spin" />
            ) : (
              <Play size={13} weight="fill" />
            )}
            {busy ? "Starting…" : "Start session"}
          </Button>
        </div>

        <div className="mt-5 flex flex-wrap items-center justify-between gap-2 border-t border-line pt-4">
          <span className="mono text-[9.5px] text-faint">
            {snapshot.registry.source} · {snapshot.registry.models.toLocaleString()} models
          </span>
          <button
            type="button"
            onClick={() => {
              setRefreshing(true);
              onRefreshRegistry()
                .then(() => setModels({}))
                .catch((err: unknown) =>
                  setError(err instanceof Error ? err.message : "refresh failed"),
                )
                .finally(() => setRefreshing(false));
            }}
            disabled={refreshing}
            className="flex items-center gap-1 text-[10px] text-faint transition-colors hover:text-ink"
          >
            <ArrowClockwise
              size={11}
              weight="bold"
              className={refreshing ? "animate-spin" : undefined}
            />
            Refresh registry
          </button>
        </div>
      </motion.div>

      <Picker
        open={providerPicker}
        onOpenChange={setProviderPicker}
        title="Providers"
        description="Key status and model counts come from models.dev and your environment."
        items={providerItems}
        selected={providerId}
        placeholder="Search 309 providers"
        emptyLabel="No provider matches that search."
        onSelect={(id) => {
          setProviderId(id);
          setModelId(null);
          setKey("");
        }}
      />

      <Picker
        open={modelPicker}
        onOpenChange={setModelPicker}
        title={provider ? `${provider.name} models` : "Models"}
        description="Only models that support tool calling are listed."
        items={modelItems}
        selected={modelId ?? undefined}
        placeholder="Search models"
        emptyLabel="No model matches that search."
        onSelect={setModelId}
      />
    </div>
  );
}
```

=== FILE: web/src/components/Picker.tsx ===
```tsx
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { MagnifyingGlass } from "@phosphor-icons/react";
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogDescription } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";

export interface PickerItem {
  id: string;
  name: string;
  subtitle?: string;
  meta?: ReactNode;
  search?: string;
}

interface PickerProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: string;
  items: PickerItem[];
  selected?: string;
  placeholder: string;
  emptyLabel: string;
  onSelect: (id: string) => void;
  footer?: ReactNode;
}

export function Picker({
  open,
  onOpenChange,
  title,
  description,
  items,
  selected,
  placeholder,
  emptyLabel,
  onSelect,
  footer,
}: PickerProps) {
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (open) {
      setQuery("");
      const selectedIndex = Math.max(
        0,
        items.findIndex((item) => item.id === selected),
      );
      setIndex(selectedIndex);
    }
  }, [open, items, selected]);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return items;
    return items.filter((item) =>
      `${item.name} ${item.id} ${item.subtitle ?? ""} ${item.search ?? ""}`
        .toLowerCase()
        .includes(needle),
    );
  }, [items, query]);

  useEffect(() => {
    setIndex((current) => Math.min(current, Math.max(filtered.length - 1, 0)));
  }, [filtered.length]);

  useEffect(() => {
    const node = listRef.current?.querySelector<HTMLElement>(`[data-index="${index}"]`);
    node?.scrollIntoView({ block: "nearest" });
  }, [index]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="w-[min(560px,calc(100vw-2rem))] max-w-[560px] gap-0 overflow-hidden p-0 sm:max-w-[560px]">
        <DialogHeader className="space-y-1 border-b border-line px-5 py-4">
          <DialogTitle className="text-[15px]">{title}</DialogTitle>
          {description && (
            <DialogDescription className="text-[12px] text-dim">{description}</DialogDescription>
          )}
        </DialogHeader>
        <div className="relative border-b border-line px-4 py-3">
          <MagnifyingGlass
            size={15}
            weight="bold"
            className="pointer-events-none absolute left-7 top-1/2 -translate-y-1/2 text-faint"
          />
          <Input
            autoFocus
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "ArrowDown") {
                event.preventDefault();
                setIndex((i) => Math.min(i + 1, filtered.length - 1));
              } else if (event.key === "ArrowUp") {
                event.preventDefault();
                setIndex((i) => Math.max(i - 1, 0));
              } else if (event.key === "Enter") {
                event.preventDefault();
                const item = filtered[index];
                if (item) {
                  onSelect(item.id);
                  onOpenChange(false);
                }
              }
            }}
            placeholder={placeholder}
            className="h-9 border-0 bg-white/[0.04] pl-9 focus-visible:ring-2 focus-visible:ring-brand/60"
            aria-label={placeholder}
          />
        </div>
        <div ref={listRef} className="max-h-[52vh] overflow-y-auto p-2">
          {filtered.length === 0 && (
            <p className="px-3 py-8 text-center text-[12.5px] text-faint">{emptyLabel}</p>
          )}
          {filtered.map((item, i) => (
            <button
              key={item.id}
              type="button"
              data-index={i}
              onClick={() => {
                onSelect(item.id);
                onOpenChange(false);
              }}
              onMouseEnter={() => setIndex(i)}
              className={`flex w-full items-center gap-3 rounded-md px-3 py-2 text-left transition-colors ${
                i === index ? "bg-white/[0.06]" : "hover:bg-white/[0.04]"
              } ${item.id === selected ? "text-ink" : "text-ink/90"}`}
            >
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[13px] font-medium">{item.name}</span>
                {item.subtitle && (
                  <span className="mono block truncate text-[10.5px] text-faint">{item.subtitle}</span>
                )}
              </span>
              {item.meta}
            </button>
          ))}
        </div>
        {footer}
      </DialogContent>
    </Dialog>
  );
}
```

=== FILE: web/src/components/ReasoningBlock.tsx ===
```tsx
import { useEffect, useState } from "react";
import { ThinkingState } from "@aicss/react/thinking-state";
import { CaretDown } from "@phosphor-icons/react";

export function ReasoningBlock({ text, live }: { text: string; live: boolean }) {
  const [open, setOpen] = useState(live);
  useEffect(() => {
    if (live) setOpen(true);
  }, [live]);
  return (
    <div className="overflow-hidden rounded-md bg-white/[0.02]">
      <button
        type="button"
        onClick={() => setOpen((value) => !value)}
        aria-expanded={open}
        className="flex w-full items-center gap-2 px-3 py-2 text-left text-[11.5px] text-dim transition-colors hover:bg-white/[0.03]"
      >
        {live ? <ThinkingState /> : <span className="text-dim">Reasoning</span>}
        <span className="mono text-[10.5px] text-faint">
          {text.length.toLocaleString()} chars
        </span>
        <CaretDown
          size={12}
          weight="bold"
          className={`ml-auto text-faint transition-transform ${open ? "rotate-180" : ""}`}
        />
      </button>
      {open && (
        <pre className="mono max-h-72 overflow-auto whitespace-pre-wrap border-t border-line/60 px-3 py-2.5 text-[11.5px] leading-5 text-dim/85">
          {text}
        </pre>
      )}
    </div>
  );
}
```

=== FILE: web/src/components/Sidebar.tsx ===
```tsx
import { useState } from "react";
import {
  ChatCircleText,
  Cpu,
  DotsThree,
  GearSix,
  PencilSimple,
  Plus,
  Trash,
  X,
} from "@phosphor-icons/react";
import { motion } from "motion/react";
import { Brand } from "@/components/Brand";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { groupDay, timeAgo, type SessionMeta, type Snapshot } from "@/lib/termagent";

interface SidebarProps {
  snapshot: Snapshot;
  activeId: string | null;
  onNew: () => void;
  onSelect: (id: string) => void;
  onRename: (id: string, title: string) => void;
  onDelete: (id: string) => Promise<void>;
  onOpenModels: () => void;
  onOpenOnboarding: () => void;
  onClose?: () => void;
}

export function Sidebar({
  snapshot,
  activeId,
  onNew,
  onSelect,
  onRename,
  onDelete,
  onOpenModels,
  onOpenOnboarding,
  onClose,
}: SidebarProps) {
  const [editing, setEditing] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [confirming, setConfirming] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const groups: Array<{ label: string; sessions: SessionMeta[] }> = [];
  for (const session of snapshot.sessions) {
    const label = groupDay(session.created);
    const group = groups.find((entry) => entry.label === label);
    if (group) group.sessions.push(session);
    else groups.push({ label, sessions: [session] });
  }

  const modelLabel = snapshot.modelName ?? snapshot.model;
  const provider = snapshot.providers.find((p) => p.id === snapshot.provider);

  return (
    <aside className="flex h-dvh w-[276px] shrink-0 flex-col border-r border-line/70 bg-[#0a0a0c]">
      <div className="flex items-center justify-between px-4 pb-2 pt-4">
        <Brand />
        {onClose && (
          <Button
            variant="ghost"
            size="icon-sm"
            onClick={onClose}
            aria-label="Close sidebar"
            className="md:hidden"
          >
            <X size={15} weight="bold" />
          </Button>
        )}
      </div>

      <div className="px-3 pb-3 pt-2">
        <Button
          onClick={onNew}
          className="h-9 w-full justify-start gap-2 rounded-md bg-brand px-3 text-[13px] font-medium text-white hover:bg-brand/90 active:scale-[0.99]"
        >
          <Plus size={14} weight="bold" />
          New session
        </Button>
      </div>

      <nav className="min-h-0 flex-1 overflow-y-auto px-2 pb-2" aria-label="Sessions">
        {snapshot.sessions.length === 0 && (
          <div className="mx-2 mt-2 rounded-md bg-white/[0.025] px-3 py-4">
            <ChatCircleText size={16} weight="bold" className="mb-2 text-faint" />
            <p className="text-[12px] leading-5 text-dim">
              No sessions yet. Send the first prompt to start one.
            </p>
          </div>
        )}
        {groups.map((group) => (
          <div key={group.label} className="mb-3">
            <p className="mono px-2 py-1.5 text-[9.5px] uppercase tracking-[0.16em] text-faint">
              {group.label}
            </p>
            {group.sessions.map((session) => {
              const active = session.id === activeId;
              return (
                <div key={session.id} className="group/session relative">
                  {editing === session.id ? (
                    <div className="px-1 py-0.5">
                      <input
                        autoFocus
                        value={draft}
                        onChange={(event) => setDraft(event.target.value)}
                        onKeyDown={(event) => {
                          if (event.key === "Enter") {
                            onRename(session.id, draft);
                            setEditing(null);
                          } else if (event.key === "Escape") {
                            setEditing(null);
                          }
                        }}
                        onBlur={() => {
                          if (draft.trim()) onRename(session.id, draft);
                          setEditing(null);
                        }}
                        className="h-8 w-full rounded-[6px] bg-white/[0.06] px-2 text-[12.5px] text-ink outline-none ring-1 ring-brand/40"
                        aria-label="Session title"
                      />
                    </div>
                  ) : (
                    <button
                      type="button"
                      onClick={() => {
                        onSelect(session.id);
                        onClose?.();
                      }}
                      className={`flex w-full flex-col items-start gap-0.5 rounded-md px-2.5 py-2 text-left transition-colors ${
                        active
                          ? "bg-white/[0.07]"
                          : "hover:bg-white/[0.04]"
                      }`}
                    >
                      <span className="flex w-full items-center gap-1.5">
                        <span
                          className={`truncate text-[12.5px] ${
                            active ? "text-ink" : "text-ink/80"
                          }`}
                        >
                          {session.title || "New session"}
                        </span>
                        {active && (
                          <span className="ml-auto size-1.5 shrink-0 rounded-full bg-brand" />
                        )}
                      </span>
                      <span className="mono w-full truncate text-[10px] text-faint">
                        {session.model} · {timeAgo(session.created)}
                      </span>
                    </button>
                  )}

                  {confirming === session.id ? (
                    <div className="mt-1 flex items-center gap-1.5 rounded-md bg-danger/10 px-2 py-1.5">
                      <span className="text-[10.5px] text-danger">Delete this session?</span>
                      <button
                        type="button"
                        onClick={() => {
                          setConfirming(null);
                          onDelete(session.id).catch((err: unknown) =>
                            setError(err instanceof Error ? err.message : "delete failed"),
                          );
                        }}
                        className="ml-auto rounded-[5px] bg-danger px-1.5 py-0.5 text-[10px] font-medium text-white"
                      >
                        Delete
                      </button>
                      <button
                        type="button"
                        onClick={() => setConfirming(null)}
                        className="rounded-[5px] px-1.5 py-0.5 text-[10px] text-dim hover:text-ink"
                      >
                        Keep
                      </button>
                    </div>
                  ) : (
                    editing !== session.id && (
                      <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                          <button
                            type="button"
                            aria-label="Session actions"
                            className="absolute right-1.5 top-1.5 grid size-6 place-items-center rounded-[5px] text-faint opacity-100 transition-opacity hover:bg-white/[0.08] hover:text-ink focus-visible:opacity-100 md:opacity-0 md:group-hover/session:opacity-100"
                          >
                            <DotsThree size={16} weight="bold" />
                          </button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="end" side="bottom" className="w-40">
                          <DropdownMenuItem
                            onClick={() => {
                              setDraft(session.title);
                              setEditing(session.id);
                            }}
                          >
                            <PencilSimple size={13} weight="bold" /> Rename
                          </DropdownMenuItem>
                          <DropdownMenuItem
                            variant="destructive"
                            onClick={() => setConfirming(session.id)}
                          >
                            <Trash size={13} weight="bold" /> Delete
                          </DropdownMenuItem>
                        </DropdownMenuContent>
                      </DropdownMenu>
                    )
                  )}
                </div>
              );
            })}
          </div>
        ))}
        {error && <p className="px-2 py-1 text-[11px] text-danger">{error}</p>}
      </nav>

      <motion.footer
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        transition={{ delay: 0.15 }}
        className="border-t border-line/70 p-3"
      >
        <button
          type="button"
          onClick={onOpenModels}
          className="flex w-full items-center gap-2.5 rounded-md bg-white/[0.035] px-2.5 py-2 text-left transition-colors hover:bg-white/[0.06]"
          aria-label="Choose a model"
        >
          <Cpu size={15} weight="bold" className="shrink-0 text-brand" />
          <span className="min-w-0 flex-1">
            <span className="block truncate text-[12px] font-medium text-ink">{modelLabel}</span>
            <span className="mono block truncate text-[10px] text-faint">
              {provider?.name ?? snapshot.provider} · {snapshot.effort}
            </span>
          </span>
        </button>
        <div className="mt-2 flex items-center justify-between px-1">
          <span className="mono text-[9.5px] text-faint">
            v{snapshot.version} · models.dev
          </span>
          <button
            type="button"
            onClick={onOpenOnboarding}
            title="Providers and keys"
            aria-label="Providers and keys"
            className="grid size-6 place-items-center rounded-[5px] text-faint transition-colors hover:bg-white/[0.06] hover:text-ink"
          >
            <GearSix size={14} weight="bold" />
          </button>
        </div>
      </motion.footer>
    </aside>
  );
}
```

=== FILE: web/src/components/ToolCard.tsx ===
```tsx
import { useState } from "react";
import { CaretDown, Check, CircleNotch, X } from "@phosphor-icons/react";
import type { ToolItem } from "@/lib/termagent";

const RISK_LABEL: Record<ToolItem["risk"], string> = {
  low: "low risk",
  medium: "medium risk",
  high: "high risk",
};

export function ToolCard({ item }: { item: ToolItem }) {
  const [open, setOpen] = useState(false);
  const lines = item.output ? item.output.split("\n") : [];
  const long = lines.length > 10;
  const shown = open || !long ? item.output : lines.slice(0, 8).join("\n");

  return (
    <div className="rounded-[10px] bg-white/[0.025] px-3.5 py-3">
      <div className="flex min-w-0 items-center gap-2.5">
        {item.running ? (
          <CircleNotch size={13} weight="bold" className="shrink-0 animate-spin text-brand" />
        ) : item.ok ? (
          <Check size={13} weight="bold" className="shrink-0 text-ok" />
        ) : (
          <X size={13} weight="bold" className="shrink-0 text-danger" />
        )}
        <span className="mono shrink-0 text-[12px] font-medium text-ink">{item.name}</span>
        <span className="mono min-w-0 flex-1 truncate text-[11.5px] text-dim">
          {item.summary}
        </span>
        {item.risk !== "low" && (
          <span
            className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-medium ${
              item.risk === "high"
                ? "bg-danger/12 text-danger"
                : "bg-warn/12 text-warn"
            }`}
          >
            {RISK_LABEL[item.risk]}
          </span>
        )}
        {!item.running && item.elapsed ? (
          <span className="mono shrink-0 text-[10.5px] text-faint">{item.elapsed} ms</span>
        ) : null}
      </div>

      {item.output && (
        <div className="mt-2.5">
          <pre
            className={`mono max-h-72 overflow-auto whitespace-pre-wrap rounded-md bg-black/35 px-3 py-2 text-[11.5px] leading-5 ${
              item.ok ? "text-dim" : "text-danger/90"
            }`}
          >
            {shown}
            {long && !open ? "\n…" : ""}
          </pre>
          {long && (
            <button
              type="button"
              onClick={() => setOpen((value) => !value)}
              className="mt-1.5 inline-flex items-center gap-1 text-[11px] text-faint transition-colors hover:text-ink"
            >
              <CaretDown
                size={11}
                weight="bold"
                className={open ? "rotate-180" : undefined}
              />
              {open ? "Collapse output" : `Show ${lines.length - 8} more lines`}
            </button>
          )}
        </div>
      )}
    </div>
  );
}
```

=== FILE: web/src/components/TopBar.tsx ===
```tsx
import { useState } from "react";
import { Cpu, GearSix, List, PencilSimple } from "@phosphor-icons/react";
import { Button } from "@/components/ui/button";
import { effortLabel, type Effort, type Snapshot } from "@/lib/termagent";

interface TopBarProps {
  snapshot: Snapshot;
  connected: boolean;
  busy: boolean;
  resolvedEffort: Effort | null;
  title: string;
  onOpenSidebar: () => void;
  onOpenModels: () => void;
  onOpenOnboarding: () => void;
  onRename: (title: string) => void;
}

export function TopBar({
  snapshot,
  connected,
  busy,
  resolvedEffort,
  title,
  onOpenSidebar,
  onOpenModels,
  onOpenOnboarding,
  onRename,
}: TopBarProps) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(title);

  const effortText =
    snapshot.effort === "auto"
      ? resolvedEffort && resolvedEffort !== "auto"
        ? `Auto → ${effortLabel(resolvedEffort)}`
        : "Auto"
      : effortLabel(snapshot.effort);

  const modelLabel = snapshot.modelName ?? snapshot.model;

  return (
    <header className="flex h-14 shrink-0 items-center gap-2 border-b border-line/70 px-3 md:px-5">
      <Button
        variant="ghost"
        size="icon-sm"
        onClick={onOpenSidebar}
        aria-label="Open sessions"
        className="md:hidden"
      >
        <List size={16} weight="bold" />
      </Button>

      <div className="min-w-0 flex-1">
        {editing ? (
          <input
            autoFocus
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            onBlur={() => {
              if (draft.trim()) onRename(draft.trim());
              setEditing(false);
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.currentTarget.blur();
              } else if (event.key === "Escape") {
                setDraft(title);
                setEditing(false);
              }
            }}
            className="h-8 w-full max-w-[420px] rounded-[6px] bg-white/[0.06] px-2 text-[13px] text-ink outline-none ring-1 ring-brand/40"
            aria-label="Session title"
          />
        ) : (
          <button
            type="button"
            onDoubleClick={() => {
              setDraft(title);
              setEditing(true);
            }}
            title="Double click to rename"
            className="group flex max-w-full items-center gap-1.5 truncate rounded px-1 py-0.5 text-left text-[13px] font-medium text-ink/90 hover:text-ink"
          >
            <span className="truncate">{title}</span>
            <PencilSimple
              size={11}
              weight="bold"
              className="shrink-0 text-faint opacity-0 transition-opacity group-hover:opacity-100"
            />
          </button>
        )}
      </div>

      <div className="flex items-center gap-1.5">
        <span
          className="mr-1 flex items-center gap-1.5"
          title={connected ? "connected" : "reconnecting"}
        >
          <span
            className={`size-1.5 rounded-full ${
              connected ? (busy ? "animate-pulse bg-brand" : "bg-ok") : "bg-warn"
            }`}
          />
          <span className="mono hidden text-[10px] text-faint sm:block">
            {connected ? (busy ? "working" : "ready") : "offline"}
          </span>
        </span>

        <Button
          variant="ghost"
          size="sm"
          onClick={onOpenModels}
          className="mono hidden h-7 max-w-[220px] gap-1.5 rounded-[6px] px-2 text-[11px] font-normal text-dim hover:text-ink sm:flex"
          title="Model picker"
        >
          <Cpu size={13} weight="bold" />
          <span className="truncate">{modelLabel}</span>
        </Button>
        <span className="mono hidden rounded-full bg-white/[0.05] px-2.5 py-1 text-[10.5px] text-dim md:block">
          {effortText}
        </span>
        <span className="mono hidden text-[10.5px] text-faint lg:block">
          {snapshot.totals.input + snapshot.totals.output > 0
            ? `${snapshot.totals.input.toLocaleString()} in / ${snapshot.totals.output.toLocaleString()} out`
            : ""}
        </span>
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={onOpenOnboarding}
          aria-label="Providers and keys"
          title="Providers and keys"
        >
          <GearSix size={15} weight="bold" />
        </Button>
      </div>
    </header>
  );
}
```
