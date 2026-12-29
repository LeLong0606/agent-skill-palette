//! Windows 11 Fluent Design 2 color tokens and surface hierarchy for Orca AK Mode Picker.
//! Keeps styling lightweight and YAGNI without replacing gpui-kit's internal theme globals.

use gpui_kit::{Rgba, rgba};

pub const UI_FONT_FAMILY: &str = "Segoe UI Variable";

#[derive(Debug, Clone, Copy)]
pub struct FluentPalette {
    pub backdrop_surface: u32,
    pub card_surface: u32,
    pub preview_surface: u32,
    pub header_surface: u32,
    pub footer_surface: u32,
    pub row_hover: u32,
    pub row_active_bg: u32,
    pub accent: u32,
    pub accent_solid: u32,
    pub accent_muted: u32,
    pub border_hairline: u32,
    pub outer_border: u32,
    pub top_specular: u32,
    pub pill_bg: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub on_accent: u32,
}

impl FluentPalette {
    pub const fn for_mode(is_light: bool) -> Self {
        if is_light {
            Self::light()
        } else {
            Self::dark()
        }
    }

    pub const fn dark() -> Self {
        Self {
            // Linear / Raycast Obsidian dark glass surfaces over WindowBackgroundAppearance::Transparent
            backdrop_surface: 0x09090bf5,
            card_surface: 0x111217fa,
            preview_surface: 0x0d0e13fa,
            header_surface: 0x0c0d12fa,
            footer_surface: 0x08090cfa,
            row_hover: 0xffffff0b,
            row_active_bg: 0x5e6ad226,
            accent: 0x818cf8ff,
            accent_solid: 0x5e6ad2ff,
            accent_muted: 0x5e6ad22e,
            border_hairline: 0x272a3688,
            outer_border: 0x272a36e6,
            top_specular: 0xffffff1a,
            pill_bg: 0xffffff0f,
            text_primary: 0xf4f5f7ff,
            text_secondary: 0xc8ccd6ff,
            text_muted: 0x8b92a5ff,
            on_accent: 0xffffffff,
        }
    }

    pub const fn light() -> Self {
        Self {
            // Argus Windows 11 Porcelain Light Fluent 2 surfaces
            backdrop_surface: 0xf6f7f9f5,
            card_surface: 0xfffffffa,
            preview_surface: 0xf9fafbfa,
            header_surface: 0xfffffffc,
            footer_surface: 0xf3f4f6fa,
            row_hover: 0x00000008,
            row_active_bg: 0x4f46e51c,
            accent: 0x4f46e5ff,
            accent_solid: 0x4f46e5ff,
            accent_muted: 0x4f46e51a,
            border_hairline: 0xe2e8f0cc,
            outer_border: 0xcbd5e1e6,
            top_specular: 0xffffffff,
            pill_bg: 0x0f172a0d,
            text_primary: 0x0f172aff,
            text_secondary: 0x334155ff,
            text_muted: 0x64748bff,
            on_accent: 0xffffffff,
        }
    }

    pub fn backdrop_surface(&self) -> Rgba {
        rgba(self.backdrop_surface)
    }

    pub fn card_surface(&self) -> Rgba {
        rgba(self.card_surface)
    }

    pub fn preview_surface(&self) -> Rgba {
        rgba(self.preview_surface)
    }

    pub fn header_surface(&self) -> Rgba {
        rgba(self.header_surface)
    }

    pub fn footer_surface(&self) -> Rgba {
        rgba(self.footer_surface)
    }

    pub fn row_hover(&self) -> Rgba {
        rgba(self.row_hover)
    }

    pub fn row_active_bg(&self) -> Rgba {
        rgba(self.row_active_bg)
    }

    pub fn accent(&self) -> Rgba {
        rgba(self.accent)
    }

    pub fn accent_solid(&self) -> Rgba {
        rgba(self.accent_solid)
    }

    pub fn accent_muted(&self) -> Rgba {
        rgba(self.accent_muted)
    }

    pub fn border_hairline(&self) -> Rgba {
        rgba(self.border_hairline)
    }

    pub fn outer_border(&self) -> Rgba {
        rgba(self.outer_border)
    }

    pub fn top_specular(&self) -> Rgba {
        rgba(self.top_specular)
    }

    pub fn pill_bg(&self) -> Rgba {
        rgba(self.pill_bg)
    }

    pub fn text_primary(&self) -> Rgba {
        rgba(self.text_primary)
    }

    pub fn text_secondary(&self) -> Rgba {
        rgba(self.text_secondary)
    }

    pub fn text_muted(&self) -> Rgba {
        rgba(self.text_muted)
    }

    pub fn on_accent(&self) -> Rgba {
        rgba(self.on_accent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgba_alpha(hex: u32) -> f64 {
        (hex & 0xFF) as f64 / 255.0
    }

    fn linearize_channel(c_u8: u8) -> f64 {
        let s = c_u8 as f64 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }

    fn relative_luminance(hex: u32) -> f64 {
        let r = ((hex >> 24) & 0xFF) as u8;
        let g = ((hex >> 16) & 0xFF) as u8;
        let b = ((hex >> 8) & 0xFF) as u8;
        0.2126 * linearize_channel(r)
            + 0.7152 * linearize_channel(g)
            + 0.0722 * linearize_channel(b)
    }

    fn contrast_ratio(fg_rgba: u32, bg_rgba: u32) -> f64 {
        let l1 = relative_luminance(fg_rgba);
        let l2 = relative_luminance(bg_rgba);
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn fluent_dark_accent_is_not_pure_white() {
        for p in [FluentPalette::dark(), FluentPalette::light()] {
            assert_ne!(p.accent & 0xFFFF_FF00, 0xFFFF_FF00);
            assert_ne!(p.accent_solid & 0xFFFF_FF00, 0xFFFF_FF00);
        }
        assert_eq!(FluentPalette::dark().accent, 0x818cf8ff);
        assert_eq!(FluentPalette::dark().accent_solid, 0x5e6ad2ff);
    }

    #[test]
    fn surface_layers_have_distinct_hierarchy() {
        for p in [FluentPalette::dark(), FluentPalette::light()] {
            assert_ne!(p.card_surface, p.backdrop_surface);
            assert_ne!(p.footer_surface, p.card_surface);
            assert_ne!(p.preview_surface, p.card_surface);
            let active_alpha = rgba_alpha(p.row_active_bg);
            assert!(
                (0.08..=0.22).contains(&active_alpha),
                "row_active_bg alpha {active_alpha} should be subtle (0.08..=0.22)"
            );
        }
    }

    #[test]
    fn foreground_contrast_is_readable() {
        for p in [FluentPalette::dark(), FluentPalette::light()] {
            let primary_cr = contrast_ratio(p.text_primary, p.card_surface);
            let preview_cr = contrast_ratio(p.text_primary, p.preview_surface);
            let muted_cr = contrast_ratio(p.text_muted, p.card_surface);
            assert!(
                primary_cr >= 7.0,
                "primary text contrast {primary_cr:.2} must be >= 7.0"
            );
            assert!(
                preview_cr >= 4.5,
                "preview text contrast {preview_cr:.2} must be >= 4.5"
            );
            assert!(
                muted_cr >= 4.5,
                "muted text contrast {muted_cr:.2} must be >= 4.5"
            );
        }
    }

    #[test]
    fn outer_border_is_not_bright_white() {
        let p = FluentPalette::dark();
        let r = (p.outer_border >> 24) & 0xFF;
        let g = (p.outer_border >> 16) & 0xFF;
        let b = (p.outer_border >> 8) & 0xFF;
        assert!(
            r < 128 && g < 128 && b < 128,
            "outer_border RGB ({r},{g},{b}) must stay dark-slate so no white rim appears"
        );
    }
}
