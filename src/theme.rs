//! Windows 11 Fluent Design 2 color tokens and surface hierarchy for Orca AK Mode Picker.
//! Keeps styling lightweight and YAGNI without replacing gpui-kit's internal theme globals.

use gpui_kit::{Rgba, rgba};

pub const UI_FONT_FAMILY: &str = "Segoe UI Variable";

#[derive(Debug, Clone, Copy)]
pub struct FluentPalette {
    pub backdrop_surface: u32,
    pub card_surface: u32,
    pub header_surface: u32,
    pub footer_surface: u32,
    pub row_hover: u32,
    pub row_active_bg: u32,
    pub accent: u32,
    pub accent_solid: u32,
    pub accent_muted: u32,
    pub border_hairline: u32,
    pub outer_border: u32,
    pub pill_bg: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
}

impl FluentPalette {
    pub const fn dark() -> Self {
        Self {
            // Self-contained dark glass surfaces over WindowBackgroundAppearance::Transparent
            // eliminate Light-Mode Windows 11 DWM white Mica bleed around rounded corners.
            backdrop_surface: 0x0d121cf2,
            card_surface: 0x131926fa,
            header_surface: 0x0d121cf7,
            footer_surface: 0x0a0e17fa,
            row_hover: 0xffffff0d,
            row_active_bg: 0x3b82f626,
            accent: 0x60a5faff,
            accent_solid: 0x3b82f6ff,
            accent_muted: 0x3b82f629,
            border_hairline: 0x33415555,
            outer_border: 0x263248d9,
            pill_bg: 0xffffff10,
            text_primary: 0xf1f5f9ff,
            text_secondary: 0xcbd5e1ff,
            text_muted: 0x94a3b8ff,
        }
    }

    pub fn backdrop_surface(&self) -> Rgba {
        rgba(self.backdrop_surface)
    }

    pub fn card_surface(&self) -> Rgba {
        rgba(self.card_surface)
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
        let p = FluentPalette::dark();
        assert_ne!(p.accent & 0xFFFF_FF00, 0xFFFF_FF00);
        assert_ne!(p.accent_solid & 0xFFFF_FF00, 0xFFFF_FF00);
        assert_eq!(p.accent, 0x60a5faff);
        assert_eq!(p.accent_solid, 0x3b82f6ff);
    }

    #[test]
    fn surface_layers_have_distinct_hierarchy() {
        let p = FluentPalette::dark();
        assert_ne!(p.card_surface, p.backdrop_surface);
        assert_ne!(p.footer_surface, p.card_surface);
        let active_alpha = rgba_alpha(p.row_active_bg);
        assert!(
            (0.10..=0.22).contains(&active_alpha),
            "row_active_bg alpha {active_alpha} should be subtle (0.10..=0.22)"
        );
    }

    #[test]
    fn foreground_contrast_is_readable() {
        let p = FluentPalette::dark();
        let primary_cr = contrast_ratio(p.text_primary, p.card_surface);
        let muted_cr = contrast_ratio(p.text_muted, p.card_surface);
        assert!(
            primary_cr >= 7.0,
            "primary text contrast {primary_cr:.2} must be >= 7.0"
        );
        assert!(
            muted_cr >= 4.5,
            "muted text contrast {muted_cr:.2} must be >= 4.5"
        );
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
