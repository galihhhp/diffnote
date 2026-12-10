use ratatui::style::Color;

#[derive(Clone, Copy)]
pub struct Theme {
    pub text: Color,
    pub muted: Color,
    pub dim: Color,
    pub accent: Color,
    pub ok: Color,
    pub warn: Color,
    pub danger: Color,
    pub select_bg: Color,
    pub add_tint: Color,
    pub remove_tint: Color,
}

pub const NAMES: [&str; 10] = [
    "dark",
    "light",
    "catppuccin-mocha",
    "catppuccin-latte",
    "dracula",
    "gruvbox-dark",
    "nord",
    "solarized-dark",
    "solarized-light",
    "tokyo-night",
];

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

impl Theme {
    pub fn new(light: bool) -> Self {
        Self::from_name(if light { "light" } else { "dark" }).unwrap_or(Self::dark())
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let theme = match name.trim() {
            "dark" => Self::dark(),
            "light" => Self::light(),
            "catppuccin-mocha" => Self {
                text: rgb(205, 214, 244),
                muted: rgb(166, 173, 200),
                dim: rgb(108, 112, 134),
                accent: rgb(137, 180, 250),
                ok: rgb(166, 227, 161),
                warn: rgb(249, 226, 175),
                danger: rgb(243, 139, 168),
                select_bg: rgb(49, 50, 68),
                add_tint: rgb(30, 58, 41),
                remove_tint: rgb(61, 31, 40),
            },
            "catppuccin-latte" => Self {
                text: rgb(76, 79, 105),
                muted: rgb(108, 111, 133),
                dim: rgb(156, 160, 176),
                accent: rgb(30, 102, 245),
                ok: rgb(64, 160, 43),
                warn: rgb(223, 142, 29),
                danger: rgb(210, 15, 57),
                select_bg: rgb(220, 224, 232),
                add_tint: rgb(214, 240, 214),
                remove_tint: rgb(247, 215, 218),
            },
            "dracula" => Self {
                text: rgb(248, 248, 242),
                muted: rgb(189, 189, 230),
                dim: rgb(98, 114, 164),
                accent: rgb(139, 233, 253),
                ok: rgb(80, 250, 123),
                warn: rgb(241, 250, 140),
                danger: rgb(255, 85, 85),
                select_bg: rgb(68, 71, 90),
                add_tint: rgb(30, 59, 38),
                remove_tint: rgb(74, 32, 38),
            },
            "gruvbox-dark" => Self {
                text: rgb(235, 219, 178),
                muted: rgb(189, 174, 147),
                dim: rgb(146, 131, 116),
                accent: rgb(131, 165, 152),
                ok: rgb(184, 187, 38),
                warn: rgb(250, 189, 47),
                danger: rgb(251, 73, 52),
                select_bg: rgb(60, 56, 54),
                add_tint: rgb(42, 58, 32),
                remove_tint: rgb(74, 37, 35),
            },
            "nord" => Self {
                text: rgb(236, 239, 244),
                muted: rgb(216, 222, 233),
                dim: rgb(123, 136, 161),
                accent: rgb(136, 192, 208),
                ok: rgb(163, 190, 140),
                warn: rgb(235, 203, 139),
                danger: rgb(191, 97, 106),
                select_bg: rgb(67, 76, 94),
                add_tint: rgb(47, 64, 52),
                remove_tint: rgb(69, 44, 47),
            },
            "solarized-dark" => Self {
                text: rgb(238, 232, 213),
                muted: rgb(147, 161, 161),
                dim: rgb(101, 123, 131),
                accent: rgb(38, 139, 210),
                ok: rgb(133, 153, 0),
                warn: rgb(181, 137, 0),
                danger: rgb(220, 50, 47),
                select_bg: rgb(7, 54, 66),
                add_tint: rgb(18, 58, 26),
                remove_tint: rgb(74, 31, 31),
            },
            "solarized-light" => Self {
                text: rgb(7, 54, 66),
                muted: rgb(88, 110, 117),
                dim: rgb(147, 161, 161),
                accent: rgb(38, 139, 210),
                ok: rgb(108, 122, 0),
                warn: rgb(163, 123, 0),
                danger: rgb(203, 75, 22),
                select_bg: rgb(228, 222, 208),
                add_tint: rgb(219, 234, 216),
                remove_tint: rgb(245, 220, 214),
            },
            "tokyo-night" => Self {
                text: rgb(192, 202, 245),
                muted: rgb(169, 177, 214),
                dim: rgb(86, 95, 137),
                accent: rgb(122, 162, 247),
                ok: rgb(158, 206, 106),
                warn: rgb(224, 175, 104),
                danger: rgb(247, 118, 142),
                select_bg: rgb(41, 46, 66),
                add_tint: rgb(34, 58, 46),
                remove_tint: rgb(66, 32, 42),
            },
            _ => return None,
        };
        Some(theme)
    }

    fn dark() -> Self {
        Self {
            text: rgb(230, 232, 236),
            muted: rgb(150, 155, 165),
            dim: rgb(96, 101, 112),
            accent: rgb(110, 170, 230),
            ok: rgb(120, 190, 140),
            warn: rgb(220, 180, 90),
            danger: rgb(220, 110, 110),
            select_bg: rgb(44, 52, 66),
            add_tint: rgb(24, 58, 32),
            remove_tint: rgb(70, 26, 30),
        }
    }

    fn light() -> Self {
        Self {
            text: rgb(32, 36, 44),
            muted: rgb(96, 102, 112),
            dim: rgb(140, 146, 156),
            accent: rgb(30, 100, 180),
            ok: rgb(30, 120, 60),
            warn: rgb(150, 100, 10),
            danger: rgb(180, 40, 40),
            select_bg: rgb(214, 224, 238),
            add_tint: rgb(198, 232, 198),
            remove_tint: rgb(240, 205, 205),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_named_theme_resolves() {
        for name in NAMES {
            let theme = Theme::from_name(name).unwrap_or_else(|| panic!("missing theme {name}"));
            assert_ne!(theme.text, theme.select_bg, "{name}");
            assert_ne!(theme.text, theme.dim, "{name}");
        }
    }

    #[test]
    fn unknown_theme_is_none_and_light_flag_still_works() {
        assert!(Theme::from_name("no-such-theme").is_none());
        assert_eq!(
            Theme::new(true).text,
            Theme::from_name("light").unwrap().text
        );
        assert_eq!(
            Theme::new(false).text,
            Theme::from_name("dark").unwrap().text
        );
    }
}
