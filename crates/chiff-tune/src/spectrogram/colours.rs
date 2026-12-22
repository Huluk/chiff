//! The level colour maps of a spectrogram, quiet to loud.

use super::image::{Rgb, ramp, rgb};

/// A level colour map, with overlay colours that stay readable on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colours {
    /// White (quiet) through blues to near black (loud).
    Blue,
    /// White (quiet) to black (loud).
    Grey,
    /// Black (quiet) to white (loud).
    GreyInverted,
    /// matplotlib's viridis: dark purple to yellow.
    Viridis,
    /// matplotlib's magma: black through purple to pale yellow.
    Magma,
    /// matplotlib's inferno: black through red to pale yellow.
    Inferno,
}

impl Colours {
    /// Every map, in the order of the command's usage.
    pub const ALL: [Colours; 6] = [
        Colours::Blue,
        Colours::Grey,
        Colours::GreyInverted,
        Colours::Viridis,
        Colours::Magma,
        Colours::Inferno,
    ];

    /// The map's name on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Colours::Blue => "blue",
            Colours::Grey => "grey",
            Colours::GreyInverted => "grey-inverted",
            Colours::Viridis => "viridis",
            Colours::Magma => "magma",
            Colours::Inferno => "inferno",
        }
    }

    /// The map named `name`, if any.
    pub fn named(name: &str) -> Option<Colours> {
        Colours::ALL.into_iter().find(|c| c.name() == name)
    }

    /// The colour at `at`, from 0 (quiet) to 1 (loud).
    pub fn level(self, at: f64) -> Rgb {
        let stops: &[Rgb] = match self {
            Colours::Blue => &BLUE,
            Colours::Grey => &[rgb(0xFFFFFF), rgb(0x000000)],
            Colours::GreyInverted => &[rgb(0x000000), rgb(0xFFFFFF)],
            Colours::Viridis => &VIRIDIS,
            Colours::Magma => &MAGMA,
            Colours::Inferno => &INFERNO,
        };
        ramp(stops, at)
    }

    /// The colour of the harmonics' marks.
    pub fn harmonics(self) -> Rgb {
        match self {
            Colours::Blue | Colours::Grey | Colours::GreyInverted => rgb(0xF47230),
            Colours::Viridis => rgb(0xFF2E88),
            Colours::Magma | Colours::Inferno => rgb(0x00D7FF),
        }
    }

    /// The colour behind the formants' labels.
    pub fn backdrop(self) -> Rgb {
        match self {
            Colours::Blue | Colours::Grey => rgb(0xFFFFFF),
            _ => rgb(0x000000),
        }
    }

    /// The colour of the formants' marks and labels.
    pub fn formants(self) -> Rgb {
        match self {
            Colours::Blue | Colours::Grey => rgb(0x008A17),
            Colours::GreyInverted | Colours::Magma | Colours::Inferno => rgb(0x2EE84A),
            Colours::Viridis => rgb(0xFFFFFF),
        }
    }
}

/// Quiet to loud: one hue, light to dark.
const BLUE: [Rgb; 7] = [
    rgb(0xFFFFFF),
    rgb(0xCCE3FD),
    rgb(0x84B9F3),
    rgb(0x338CED),
    rgb(0x1B64BE),
    rgb(0x0E3D7E),
    rgb(0x061A36),
];

/// matplotlib's viridis (CC0), every fifth of its 256 entries.
const VIRIDIS: [Rgb; 52] = [
    rgb(0x440154),
    rgb(0x46085C),
    rgb(0x471063),
    rgb(0x481769),
    rgb(0x481D6F),
    rgb(0x482475),
    rgb(0x472A7A),
    rgb(0x46307E),
    rgb(0x453781),
    rgb(0x433D84),
    rgb(0x414287),
    rgb(0x3F4889),
    rgb(0x3D4E8A),
    rgb(0x3A538B),
    rgb(0x38598C),
    rgb(0x355E8D),
    rgb(0x33638D),
    rgb(0x31688E),
    rgb(0x2E6D8E),
    rgb(0x2C718E),
    rgb(0x2A768E),
    rgb(0x297B8E),
    rgb(0x27808E),
    rgb(0x25848E),
    rgb(0x23898E),
    rgb(0x218E8D),
    rgb(0x20928C),
    rgb(0x1F978B),
    rgb(0x1E9C89),
    rgb(0x1FA188),
    rgb(0x21A585),
    rgb(0x24AA83),
    rgb(0x28AE80),
    rgb(0x2EB37C),
    rgb(0x35B779),
    rgb(0x3DBC74),
    rgb(0x46C06F),
    rgb(0x50C46A),
    rgb(0x5AC864),
    rgb(0x65CB5E),
    rgb(0x70CF57),
    rgb(0x7CD250),
    rgb(0x89D548),
    rgb(0x95D840),
    rgb(0xA2DA37),
    rgb(0xB0DD2F),
    rgb(0xBDDF26),
    rgb(0xCAE11F),
    rgb(0xD8E219),
    rgb(0xE5E419),
    rgb(0xF1E51D),
    rgb(0xFDE725),
];

/// matplotlib's magma (CC0), every fifth of its 256 entries.
const MAGMA: [Rgb; 52] = [
    rgb(0x000004),
    rgb(0x02020B),
    rgb(0x050416),
    rgb(0x090720),
    rgb(0x0E0B2B),
    rgb(0x140E36),
    rgb(0x1A1042),
    rgb(0x21114E),
    rgb(0x29115A),
    rgb(0x311165),
    rgb(0x390F6E),
    rgb(0x420F75),
    rgb(0x4A1079),
    rgb(0x52137C),
    rgb(0x5A167E),
    rgb(0x621980),
    rgb(0x6A1C81),
    rgb(0x721F81),
    rgb(0x792282),
    rgb(0x812581),
    rgb(0x892881),
    rgb(0x912B81),
    rgb(0x992D80),
    rgb(0xA1307E),
    rgb(0xAA337D),
    rgb(0xB2357B),
    rgb(0xBA3878),
    rgb(0xC23B75),
    rgb(0xCA3E72),
    rgb(0xD2426F),
    rgb(0xD9466B),
    rgb(0xE04C67),
    rgb(0xE75263),
    rgb(0xEC5860),
    rgb(0xF1605D),
    rgb(0xF4695C),
    rgb(0xF7725C),
    rgb(0xF97B5D),
    rgb(0xFB8560),
    rgb(0xFC8E64),
    rgb(0xFD9869),
    rgb(0xFEA16E),
    rgb(0xFEAA74),
    rgb(0xFEB47B),
    rgb(0xFEBD82),
    rgb(0xFEC68A),
    rgb(0xFECF92),
    rgb(0xFED89A),
    rgb(0xFDE2A3),
    rgb(0xFDEBAC),
    rgb(0xFCF4B6),
    rgb(0xFCFDBF),
];

/// matplotlib's inferno (CC0), every fifth of its 256 entries.
const INFERNO: [Rgb; 52] = [
    rgb(0x000004),
    rgb(0x02020C),
    rgb(0x050417),
    rgb(0x0A0722),
    rgb(0x10092D),
    rgb(0x160B39),
    rgb(0x1E0C45),
    rgb(0x260C51),
    rgb(0x2F0A5B),
    rgb(0x380962),
    rgb(0x400A67),
    rgb(0x490B6A),
    rgb(0x510E6C),
    rgb(0x59106E),
    rgb(0x61136E),
    rgb(0x69166E),
    rgb(0x71196E),
    rgb(0x781C6D),
    rgb(0x801F6C),
    rgb(0x88226A),
    rgb(0x902568),
    rgb(0x982766),
    rgb(0xA02A63),
    rgb(0xA82E5F),
    rgb(0xB0315B),
    rgb(0xB73557),
    rgb(0xBF3952),
    rgb(0xC63D4D),
    rgb(0xCC4248),
    rgb(0xD34743),
    rgb(0xD94D3D),
    rgb(0xDF5337),
    rgb(0xE45A31),
    rgb(0xE9612B),
    rgb(0xED6925),
    rgb(0xF1711F),
    rgb(0xF47918),
    rgb(0xF78212),
    rgb(0xF98B0B),
    rgb(0xFA9407),
    rgb(0xFB9D07),
    rgb(0xFCA60C),
    rgb(0xFCB014),
    rgb(0xFBBA1F),
    rgb(0xFAC42A),
    rgb(0xF8CD37),
    rgb(0xF6D746),
    rgb(0xF4E156),
    rgb(0xF2EA69),
    rgb(0xF2F27D),
    rgb(0xF5F992),
    rgb(0xFCFFA4),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// CIE L* of `c`, from 0 (black) to 100 (white).
    fn lightness(c: Rgb) -> f64 {
        let linear = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let y = 0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2]);
        if y > 216.0 / 24_389.0 {
            116.0 * y.cbrt() - 16.0
        } else {
            y * 24_389.0 / 27.0
        }
    }

    #[test]
    fn maps_end_where_named_and_change_lightness_one_way() {
        let ends = [
            (Colours::Blue, 0xFFFFFF, 0x061A36),
            (Colours::Grey, 0xFFFFFF, 0x000000),
            (Colours::GreyInverted, 0x000000, 0xFFFFFF),
            (Colours::Viridis, 0x440154, 0xFDE725),
            (Colours::Magma, 0x000004, 0xFCFDBF),
            (Colours::Inferno, 0x000004, 0xFCFFA4),
        ];
        for (map, quiet, loud) in ends {
            assert_eq!(map.level(0.0), rgb(quiet), "{}", map.name());
            assert_eq!(map.level(1.0), rgb(loud), "{}", map.name());
            assert_eq!(Colours::named(map.name()), Some(map));
            let rising = lightness(rgb(loud)) > lightness(rgb(quiet));
            let steps: Vec<f64> = (0..=500)
                .map(|i| lightness(map.level(f64::from(i) / 500.0)))
                .collect();
            for pair in steps.windows(2) {
                let step = if rising {
                    pair[1] - pair[0]
                } else {
                    pair[0] - pair[1]
                };
                assert!(step > -0.5, "{}: {pair:?}", map.name());
            }
        }
        assert_eq!(Colours::named("jet"), None);
    }
}
