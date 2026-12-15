use ratatui::style::Color;

/// Colour roles used by the whole UI.
///
/// * `bg`     – painted behind every cell (`Color::Reset` keeps the terminal's own).
/// * `fg`     – body text.
/// * `dim`    – secondary text, hints, metadata.
/// * `accent` – the signature colour (prompts, selection, brand).
/// * `glow`   – the hot highlight (cursor, active pulse, banner top).
/// * `edge`   – borders, rules and gutters.
/// * `panel`  – raised surfaces (code blocks, modals).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub name: &'static str,
    pub bg: Color,
    pub fg: Color,
    pub dim: Color,
    pub accent: Color,
    pub glow: Color,
    pub edge: Color,
    pub ok: Color,
    pub warn: Color,
    pub err: Color,
    pub panel: Color,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

/// Compact constructor for the stock (non-hacker) themes: they keep the
/// terminal background and reuse `accent`/`dim` for glow/edge.
#[allow(clippy::too_many_arguments)]
const fn stock(
    name: &'static str,
    fg: Color,
    dim: Color,
    accent: Color,
    ok: Color,
    warn: Color,
    err: Color,
    panel: Color,
) -> Palette {
    Palette {
        name,
        bg: Color::Reset,
        fg,
        dim,
        accent,
        glow: accent,
        edge: dim,
        ok,
        warn,
        err,
        panel,
    }
}

pub const THEMES: &[Palette] = &[
    // ── RIX signature: poison violet on void black ───────────────────────
    Palette {
        name: "evil",
        bg: rgb(0x08, 0x07, 0x0d),
        fg: rgb(0xe8, 0xe4, 0xf2),
        dim: rgb(0x74, 0x6c, 0x88),
        accent: rgb(0xa6, 0x3c, 0xff),
        glow: rgb(0xd6, 0x9a, 0xff),
        edge: rgb(0x3a, 0x22, 0x55),
        ok: rgb(0x49, 0xf2, 0xa0),
        warn: rgb(0xff, 0xc2, 0x4d),
        err: rgb(0xff, 0x37, 0x62),
        panel: rgb(0x12, 0x0d, 0x1c),
    },
    // FSociety red on near-black, the old signature.
    Palette {
        name: "fsociety",
        bg: rgb(0x07, 0x05, 0x05),
        fg: rgb(0xec, 0xe6, 0xe6),
        dim: rgb(0x93, 0x78, 0x78),
        accent: rgb(0xff, 0x2a, 0x2a),
        glow: rgb(0xff, 0x6b, 0x6b),
        edge: rgb(0x8a, 0x14, 0x18),
        ok: rgb(0x4d, 0xff, 0x88),
        warn: rgb(0xff, 0xb4, 0x2e),
        err: rgb(0xff, 0x2e, 0x7e),
        panel: rgb(0x16, 0x07, 0x08),
    },
    // Deeper, darker crimson. Easier on the eyes in a dark room.
    Palette {
        name: "blood",
        bg: rgb(0x00, 0x00, 0x00),
        fg: rgb(0xd9, 0xcf, 0xcf),
        dim: rgb(0x7a, 0x60, 0x60),
        accent: rgb(0xd1, 0x10, 0x1c),
        glow: rgb(0xff, 0x3b, 0x3b),
        edge: rgb(0x5e, 0x0b, 0x10),
        ok: rgb(0x3c, 0xd0, 0x70),
        warn: rgb(0xe8, 0xa1, 0x30),
        err: rgb(0xff, 0x44, 0x88),
        panel: rgb(0x10, 0x04, 0x05),
    },
    // Classic green phosphor terminal.
    Palette {
        name: "matrix",
        bg: rgb(0x00, 0x05, 0x02),
        fg: rgb(0xc8, 0xf5, 0xd6),
        dim: rgb(0x4f, 0x8a, 0x66),
        accent: rgb(0x00, 0xff, 0x6a),
        glow: rgb(0x9a, 0xff, 0xc0),
        edge: rgb(0x0b, 0x6b, 0x38),
        ok: rgb(0x00, 0xff, 0x6a),
        warn: rgb(0xf6, 0xd3, 0x2d),
        err: rgb(0xff, 0x3b, 0x4e),
        panel: rgb(0x03, 0x14, 0x0b),
    },
    // Molten: ember orange on char black.
    Palette {
        name: "inferno",
        bg: rgb(0x0a, 0x06, 0x03),
        fg: rgb(0xf2, 0xe2, 0xd0),
        dim: rgb(0x8a, 0x6e, 0x58),
        accent: rgb(0xff, 0x5e, 0x1a),
        glow: rgb(0xff, 0xa5, 0x4d),
        edge: rgb(0x5e, 0x2a, 0x0d),
        ok: rgb(0x54, 0xf0, 0x8c),
        warn: rgb(0xff, 0xc9, 0x3d),
        err: rgb(0xff, 0x2e, 0x4c),
        panel: rgb(0x1a, 0x0d, 0x06),
    },
    // Cold steel: arctic cyan on deep slate.
    Palette {
        name: "ice",
        bg: rgb(0x04, 0x08, 0x0e),
        fg: rgb(0xdc, 0xe8, 0xf4),
        dim: rgb(0x64, 0x78, 0x92),
        accent: rgb(0x3c, 0xc8, 0xff),
        glow: rgb(0x9a, 0xe4, 0xff),
        edge: rgb(0x1a, 0x3a, 0x54),
        ok: rgb(0x4d, 0xf0, 0xb4),
        warn: rgb(0xf6, 0xd3, 0x5d),
        err: rgb(0xff, 0x4d, 0x6e),
        panel: rgb(0x0a, 0x14, 0x20),
    },
    stock(
        "tokyo-night",
        rgb(0xc0, 0xca, 0xf5),
        rgb(0x56, 0x5f, 0x89),
        rgb(0x7a, 0xa2, 0xf7),
        rgb(0x9e, 0xce, 0x6a),
        rgb(0xe0, 0xaf, 0x68),
        rgb(0xf7, 0x76, 0x8e),
        rgb(0x1a, 0x1b, 0x26),
    ),
    stock(
        "catppuccin",
        rgb(0xcd, 0xd6, 0xf4),
        rgb(0x7f, 0x84, 0x9c),
        rgb(0x89, 0xb4, 0xfa),
        rgb(0xa6, 0xe3, 0xa1),
        rgb(0xf9, 0xe2, 0xaf),
        rgb(0xf3, 0x8b, 0xa8),
        rgb(0x1e, 0x1e, 0x2e),
    ),
    stock(
        "gruvbox",
        rgb(0xeb, 0xdb, 0xb2),
        rgb(0x92, 0x83, 0x74),
        rgb(0x83, 0xa5, 0x98),
        rgb(0xb8, 0xbb, 0x26),
        rgb(0xfa, 0xbd, 0x2f),
        rgb(0xfb, 0x49, 0x34),
        rgb(0x28, 0x28, 0x28),
    ),
    stock(
        "nord",
        rgb(0xd8, 0xde, 0xe9),
        rgb(0x61, 0x6e, 0x88),
        rgb(0x88, 0xc0, 0xd0),
        rgb(0xa3, 0xbe, 0x8c),
        rgb(0xeb, 0xcb, 0x8b),
        rgb(0xbf, 0x61, 0x6a),
        rgb(0x2e, 0x34, 0x40),
    ),
    stock(
        "vercel",
        rgb(0xed, 0xed, 0xed),
        rgb(0x8f, 0x8f, 0x8f),
        rgb(0x52, 0xae, 0xff),
        rgb(0x45, 0xa2, 0x9f),
        rgb(0xf7, 0x5e, 0x00),
        rgb(0xff, 0x00, 0x89),
        rgb(0x16, 0x16, 0x16),
    ),
    stock(
        "rosepine",
        rgb(0xe0, 0xde, 0xf4),
        rgb(0x6e, 0x6a, 0x86),
        rgb(0xc4, 0xa7, 0xf5),
        rgb(0x9c, 0xcf, 0xd8),
        rgb(0xf6, 0xc1, 0x77),
        rgb(0xeb, 0x6f, 0x92),
        rgb(0x1f, 0x1d, 0x2e),
    ),
    stock(
        "amoled",
        rgb(0xf2, 0xf2, 0xf2),
        rgb(0x7a, 0x7a, 0x7a),
        rgb(0x4c, 0x9a, 0xff),
        rgb(0x2f, 0xd0, 0x6f),
        rgb(0xff, 0xc4, 0x2e),
        rgb(0xff, 0x3b, 0x30),
        Color::Black,
    ),
];

/// Look a theme up by name. The old default (`opencode`) and any unknown
/// name resolve to the signature `fsociety` theme, so existing configs pick
/// up the new look without editing anything.
pub fn get(name: &str) -> Palette {
    THEMES
        .iter()
        .find(|t| t.name == name)
        .copied()
        .unwrap_or(THEMES[0])
}

pub fn next(name: &str) -> Palette {
    let idx = THEMES.iter().position(|t| t.name == name).unwrap_or(0);
    THEMES[(idx + 1) % THEMES.len()]
}

pub fn names() -> Vec<&'static str> {
    THEMES.iter().map(|t| t.name).collect()
}

/// Linear blend between two RGB colours (`t` in 0.0..=1.0). Non-RGB colours
/// are returned unchanged so stock/ANSI themes degrade gracefully.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    match (a, b) {
        (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) => {
            let t = t.clamp(0.0, 1.0);
            let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
            Color::Rgb(lerp(ar, br), lerp(ag, bg), lerp(ab, bb))
        }
        _ => a,
    }
}
