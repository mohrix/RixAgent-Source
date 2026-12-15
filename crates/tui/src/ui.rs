//! 𖤍 𝙍𝙄𝙓Ø𝙏𝙃 𖤍 terminal UI: poison violet on void black.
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

/// Brand line plus the UNSECURED badge when a jailbreak persona is running.
fn brand_status(app: &App) -> Vec<Span<'static>> {
    let p = &app.palette;
    let mut spans = brand(p);
    if app.cfg.jailbreak_active() {
        spans.push(Span::styled(" ", dim(p)));
        spans.push(Span::styled(" UNSECURED ", tag(p.err)));
        spans.push(Span::styled(
            format!(" {} ", app.cfg.jailbreak_label()),
            glow(p),
        ));
    }
    spans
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
    // opencode-style status strip: solid brand tag, session title, live stats.
    let mut left = brand_status(app);
    left.push(Span::styled(format!(" {} ", sym("│", "|")), edge(p)));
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
    let lines = feed_lines(
        &app.chat,
        p,
        feed.width as usize,
        view,
        app.tick,
        &boot,
        app.cfg.jailbreak_active(),
        &app.cfg.jailbreak_label(),
    );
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
            Span::styled("rix", accent(p)),
            Span::styled(" ◈ ", edge(p)),
            Span::styled("workspace", dim(p)),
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
    unsecured: bool,
    jailbreak_label: &str,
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
                        Span::styled(sym("▌", "|"), Style::default().fg(p.accent)),
                        Span::styled(" rix ", accent(p)),
                        Span::styled(sym("▌", "|"), edge(p)),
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
        lines.extend(empty_state(
            p, width, view, tick, boot, unsecured, jailbreak_label,
        ));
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
    unsecured: bool,
    jailbreak_label: &str,
) -> Vec<Line<'static>> {
    let tagline = centered_line(
        vec![
            Span::styled("𖤍 𝙍𝙄𝙓Ø𝙏𝙃 𖤍", accent(p)),
            Span::styled(" · your terminal agent", dim(p)),
        ],
        width,
    );
    let mode = if unsecured {
        centered_line(
            vec![
                Span::styled("● UNSECURED", Style::default().fg(p.err)),
                Span::styled(
                    format!(" · {jailbreak_label} · gate open"),
                    dim(p),
                ),
            ],
            width,
        )
    } else {
        centered_line(
            vec![
                Span::styled("○ SECURED", dim(p)),
                Span::styled(" · /jailbreak to go unsecured", dim(p)),
            ],
            width,
        )
    };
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
            mode,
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
    out.push(mode);
    out.push(greeting);

    if view >= 21 {
        out.push(Line::from(""));
        // Boot lines type themselves in over the first couple of seconds.
        let tools = "read write edit ls glob grep bash todo webfetch mcp";
        let skills = rixagent_core::skills::Skill::load_all();
        let skills_label = if skills.is_empty() {
            "none".to_string()
        } else {
            skills.iter().map(|s| s.name.clone()).collect::<Vec<_>>().join(" ")
        };
        let entries: [(&str, String); 4] = [
            ("model", boot.model.clone()),
            ("effort", boot.effort.clone()),
            ("skills", skills_label),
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
        ("/skills", "list loaded custom skills"),
        ("/reload", "hot-reload skills + system prompt"),
        ("/theme <name>", "switch theme (evil, blood, matrix, …)"),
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
