use gpui_kit::{Hsla, Rgba, hsla, rgb};

/// Dual-surface precision color system combining:
/// - Obsidian Command (Dark): Paradox HOI4 brass/steel + OKX deep charcoal terminal
/// - Swiss Daylight (Light): Apple HIG / Swiss International typographic paper
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    ObsidianCommand,
    SwissDaylight,
}

#[derive(Debug, Clone, Copy)]
pub struct UiPalette {
    pub is_dark: bool,
    pub paper: u32,
    pub chrome: u32,
    pub panel: u32,
    pub card_elevated: u32,
    pub inset: u32,
    pub ink_primary: u32,
    pub ink_secondary: u32,
    pub ink_muted: u32,
    pub hairline: u32,
    pub brass_accent: u32,
    pub brass_border: u32,
    pub brass_soft: u32,
    pub accent_teal: u32,
    pub accent_amber: u32,
    pub bull_green: u32,
    pub bear_red: u32,
    pub info_blue: u32,
}

impl UiPalette {
    #[inline]
    pub fn col(&self, hex: u32) -> Rgba {
        rgb(hex)
    }

    #[inline]
    pub fn hsla(&self, hex: u32) -> Hsla {
        rgb(hex).into()
    }

    #[inline]
    pub fn hsla_alpha(&self, hex: u32, alpha: f32) -> Hsla {
        let mut c: Hsla = rgb(hex).into();
        c.a = alpha.clamp(0.0, 1.0);
        c
    }

    #[inline]
    pub fn grid_line(&self) -> Hsla {
        if self.is_dark {
            hsla(0.60, 0.14, 0.28, 0.35)
        } else {
            hsla(0.10, 0.10, 0.65, 0.30)
        }
    }
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            ThemeMode::ObsidianCommand => ThemeMode::SwissDaylight,
            ThemeMode::SwissDaylight => ThemeMode::ObsidianCommand,
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            ThemeMode::ObsidianCommand => "暗墨指挥台",
            ThemeMode::SwissDaylight => "瑞士日光纸",
        }
    }

    pub fn palette(self) -> UiPalette {
        match self {
            ThemeMode::ObsidianCommand => UiPalette {
                is_dark: true,
                paper: 0x0D1015,
                chrome: 0x12161E,
                panel: 0x161B24,
                card_elevated: 0x1D232E,
                inset: 0x10141B,
                ink_primary: 0xF1F4F8,
                ink_secondary: 0xC5CEDB,
                ink_muted: 0x7E8B9E,
                hairline: 0x262E3C,
                brass_accent: 0xD4A84B,
                brass_border: 0x6A5323,
                brass_soft: 0x241E14,
                accent_teal: 0x4BB8B0,
                accent_amber: 0xE5A243,
                bull_green: 0x00C087,
                bear_red: 0xF6465D,
                info_blue: 0x4E8DF5,
            },
            ThemeMode::SwissDaylight => UiPalette {
                is_dark: false,
                paper: 0xF5F2EB,
                chrome: 0xECE8DF,
                panel: 0xFFFFFF,
                card_elevated: 0xF9F7F3,
                inset: 0xEAE5DA,
                ink_primary: 0x141820,
                ink_secondary: 0x3A4352,
                ink_muted: 0x6A7485,
                hairline: 0xD6CFC2,
                brass_accent: 0x996B15,
                brass_border: 0xC6A969,
                brass_soft: 0xF5EEDB,
                accent_teal: 0x0E7C7B,
                accent_amber: 0xB86A0B,
                bull_green: 0x0D9468,
                bear_red: 0xD92D45,
                info_blue: 0x1D63DC,
            },
        }
    }
}
