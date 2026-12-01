//! Maps validated native settings to the existing Build 23 color model.
use pw_settings::{SettingsState, TintPreset};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Tint {
    Preset(TintPreset),
    Custom(u16),
}

thread_local! {
    static LAST_COLOR: Cell<Option<(Tint, u32)>> = const { Cell::new(None) };
}

impl Tint {
    pub(super) const DEFAULT: Self = Self::Preset(TintPreset::Violet);
    pub(super) const PRESETS: [&'static str; 6] = [
        TintPreset::Violet.label(),
        TintPreset::Cobalt.label(),
        TintPreset::Mint.label(),
        TintPreset::Slate.label(),
        TintPreset::Sunset.label(),
        TintPreset::Rose.label(),
    ];

    pub(super) fn from_saved(preset: &str, hue: Option<u64>) -> Self {
        if preset == "custom" {
            return hue
                .filter(|&n| n <= 360)
                .map_or(Self::DEFAULT, |n| Self::Custom(n as u16));
        }
        TintPreset::ALL
            .into_iter()
            .find(|p| p.id() == preset)
            .map_or(Self::DEFAULT, Self::Preset)
    }

    pub(super) fn from_index(index: usize) -> Option<Self> {
        TintPreset::ALL.get(index).copied().map(Self::Preset)
    }

    pub(super) fn index(self) -> Option<usize> {
        TintPreset::ALL
            .into_iter()
            .position(|p| self == Self::Preset(p))
    }

    pub(super) fn parts(self) -> (&'static str, Option<u16>) {
        match self {
            Self::Preset(preset) => (preset.id(), None),
            Self::Custom(hue) => ("custom", Some(hue)),
        }
    }

    pub(super) fn hue(self) -> u16 {
        match self {
            Self::Preset(preset) => preset.hue(),
            Self::Custom(hue) => hue,
        }
    }

    fn hex(self) -> String {
        match self {
            Self::Preset(preset) => preset.accent_hex(),
            Self::Custom(hue) => {
                let mut state = SettingsState::new();
                let _ = state.set_tint_hue(hue);
                state.accent_hex().to_owned()
            }
        }
    }

    pub(super) fn colorref(self) -> u32 {
        LAST_COLOR.with(|cache| {
            if let Some((last, color)) = cache.get() {
                if last == self {
                    return color;
                }
            }
            let hex = self.hex();
            // CSS order is RRGGBB; GDI COLORREF byte order is 00BBGGRR.
            let rgb = u32::from_str_radix(&hex[1..], 16).expect("settings emits sRGB hex");
            let color = rgb.swap_bytes() >> 8;
            cache.set(Some((self, color)));
            color
        })
    }

    pub(super) fn color_label(self) -> String {
        let rgb = (self.colorref() << 8).swap_bytes();
        format!("{}°  #{rgb:06x}", self.hue())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_gdi_color_is_not_the_preset_or_a_byte_swapped_label() {
        let custom = Tint::from_saved("custom", Some(187));
        assert_eq!(custom.parts(), ("custom", Some(187)));
        assert_eq!(custom.index(), None);
        assert_eq!(custom.colorref(), 0x0091_9b00);
        assert_eq!(custom.color_label(), "187°  #009b91");
        assert_eq!(Tint::DEFAULT.colorref(), 0x00ea_6791);
        assert_eq!(custom.colorref(), 0x0091_9b00);
    }

    #[test]
    fn legacy_presets_and_reset_do_not_inherit_custom_hue() {
        let slate = Tint::from_saved("slate", Some(187));
        assert_eq!(slate.parts(), ("slate", None));
        assert_eq!(slate.index(), Some(3));
        assert_eq!(slate.color_label(), "245°  #7d8892");
        assert_eq!(Tint::from_index(0), Some(Tint::DEFAULT));
        assert_eq!(Tint::DEFAULT.parts(), ("violet", None));
        assert_eq!(Tint::from_index(6), None);
    }

    #[test]
    fn invalid_custom_values_fall_back_without_wrapping() {
        for invalid in [None, Some(361), Some(u64::MAX)] {
            assert_eq!(Tint::from_saved("custom", invalid), Tint::DEFAULT);
        }
        assert_eq!(Tint::from_saved("unknown", Some(187)), Tint::DEFAULT);
        assert_eq!(Tint::from_saved("custom", Some(0)).hue(), 0);
        assert_eq!(Tint::from_saved("custom", Some(360)).hue(), 360);
    }
}
