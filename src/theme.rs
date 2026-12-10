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

impl Theme {
    pub fn new(light: bool) -> Self {
        if light {
            Self {
                text: Color::Rgb(32, 36, 44),
                muted: Color::Rgb(96, 102, 112),
                dim: Color::Rgb(140, 146, 156),
                accent: Color::Rgb(30, 100, 180),
                ok: Color::Rgb(30, 120, 60),
                warn: Color::Rgb(150, 100, 10),
                danger: Color::Rgb(180, 40, 40),
                select_bg: Color::Rgb(214, 224, 238),
                add_tint: Color::Rgb(198, 232, 198),
                remove_tint: Color::Rgb(240, 205, 205),
            }
        } else {
            Self {
                text: Color::Rgb(230, 232, 236),
                muted: Color::Rgb(150, 155, 165),
                dim: Color::Rgb(96, 101, 112),
                accent: Color::Rgb(110, 170, 230),
                ok: Color::Rgb(120, 190, 140),
                warn: Color::Rgb(220, 180, 90),
                danger: Color::Rgb(220, 110, 110),
                select_bg: Color::Rgb(44, 52, 66),
                add_tint: Color::Rgb(24, 58, 32),
                remove_tint: Color::Rgb(70, 26, 30),
            }
        }
    }
}
