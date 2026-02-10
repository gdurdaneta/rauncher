use iced::widget::{button, container, scrollable, text, text_input};
use iced::{Background, Border, Color, Shadow, Theme};

use crate::config::{parse_hex_color, Config};

/// Colores del tema cacheados (ya parseados desde hex).
#[derive(Debug, Clone)]
pub struct ThemeColors {
    pub background: Color,
    pub input_background: Color,
    pub input_text: Color,
    pub input_placeholder: Color,
    pub separator: Color,
    pub item_text: Color,
    pub item_description: Color,
    pub item_hover: Color,
    pub item_selected: Color,
    pub accent: Color,
    pub scrollbar: Color,
    pub scrollbar_hover: Color,
}

impl ThemeColors {
    /// Crea los colores del tema desde la configuración.
    pub fn from_config(config: &Config) -> Self {
        Self {
            background: parse_hex_color(&config.colors.background),
            input_background: parse_hex_color(&config.colors.input_background),
            input_text: parse_hex_color(&config.colors.input_text),
            input_placeholder: parse_hex_color(&config.colors.input_placeholder),
            separator: parse_hex_color(&config.colors.separator),
            item_text: parse_hex_color(&config.colors.item_text),
            item_description: parse_hex_color(&config.colors.item_description),
            item_hover: parse_hex_color(&config.colors.item_hover),
            item_selected: parse_hex_color(&config.colors.item_selected),
            accent: parse_hex_color(&config.colors.accent),
            scrollbar: parse_hex_color(&config.colors.scrollbar),
            scrollbar_hover: parse_hex_color(&config.colors.scrollbar_hover),
        }
    }
}

// ─── Contenedor principal (fondo con bordes redondeados y sombra) ───────────

pub fn main_container_style(
    colors: &ThemeColors,
    border_radius: f32,
) -> impl Fn(&Theme) -> container::Style + '_ {
    let radius = border_radius;
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(colors.background)),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: radius.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 20.0,
        },
        ..Default::default()
    }
}

// ─── Search input estilo Spotlight (sin bordes, limpio, grande) ────────────

pub fn search_input_style(
    colors: &ThemeColors,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + '_ {
    move |_theme: &Theme, _status: text_input::Status| {
        text_input::Style {
            background: Background::Color(colors.input_background),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 0.0.into(),
            },
            icon: colors.input_placeholder,
            placeholder: colors.input_placeholder,
            value: colors.input_text,
            selection: colors.accent,
        }
    }
}

// ─── Separador entre search y resultados ────────────────────────────────────

pub fn separator_style(
    colors: &ThemeColors,
) -> impl Fn(&Theme) -> container::Style + '_ {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(colors.separator)),
        ..Default::default()
    }
}

// ─── Items de resultado ─────────────────────────────────────────────────────

pub fn result_item_style(
    colors: &ThemeColors,
    is_selected: bool,
    border_radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + '_ {
    let radius = border_radius;
    move |_theme: &Theme, status: button::Status| {
        let bg = if is_selected {
            colors.item_selected
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => colors.item_hover,
                _ => Color::TRANSPARENT,
            }
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: colors.item_text,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: (radius * 0.5).into(),
            },
            ..Default::default()
        }
    }
}

// ─── Texto de descripción ───────────────────────────────────────────────────

pub fn description_text_style(colors: &ThemeColors) -> impl Fn(&Theme) -> text::Style + '_ {
    move |_theme: &Theme| text::Style {
        color: Some(colors.item_description),
    }
}

// ─── Texto de acento (icono de búsqueda) ────────────────────────────────────

pub fn accent_text_style(colors: &ThemeColors) -> impl Fn(&Theme) -> text::Style + '_ {
    move |_theme: &Theme| text::Style {
        color: Some(colors.accent),
    }
}

// ─── Scrollable ─────────────────────────────────────────────────────────────

pub fn scrollbar_style(
    colors: &ThemeColors,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style + '_ {
    move |_theme: &Theme, status: scrollable::Status| {
        let scrollbar_color = match status {
            scrollable::Status::Hovered { .. } => colors.scrollbar_hover,
            _ => colors.scrollbar,
        };

        scrollable::Style {
            container: container::Style::default(),
            vertical_rail: scrollable::Rail {
                background: None,
                border: Border::default(),
                scroller: scrollable::Scroller {
                    background: Background::Color(scrollbar_color),
                    border: Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                },
            },
            horizontal_rail: scrollable::Rail {
                background: None,
                border: Border::default(),
                scroller: scrollable::Scroller {
                    background: Background::Color(scrollbar_color),
                    border: Border::default(),
                },
            },
            gap: None,
            auto_scroll: scrollable::AutoScroll {
                background: Background::Color(Color::TRANSPARENT),
                border: Border::default(),
                shadow: Shadow::default(),
                icon: Color::TRANSPARENT,
            },
        }
    }
}
