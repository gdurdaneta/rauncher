mod app;
mod config;
mod desktop_entry;
mod icon;
mod search;
mod theme;
mod window_manager;

use app::App;
use iced::window;
use iced::Theme;

/// Altura inicial: solo la barra de búsqueda.
const INITIAL_HEIGHT: f32 = 76.0;

fn app_theme(_app: &App) -> Theme {
    Theme::CatppuccinMocha
}

fn main() -> iced::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp(None)
        .init();

    log::info!("Iniciando Rauncher...");

    let config = config::Config::load();
    let width = config.window.width;

    // En Hyprland: configurar reglas por class: ANTES de crear la ventana.
    // Esto elimina el flash de tiling porque Hyprland ya sabe que es flotante.
    if window_manager::is_hyprland() {
        window_manager::set_hyprland_window_rules(width as u32, INITIAL_HEIGHT as u32);
    }

    iced::application(App::new, App::update, App::view)
        .title(App::title)
        .subscription(App::subscription)
        .window(window::Settings {
            size: iced::Size::new(width, INITIAL_HEIGHT),
            decorations: false,
            transparent: false,
            level: window::Level::AlwaysOnTop,
            position: window::Position::Centered,
            resizable: true,
            platform_specific: window::settings::PlatformSpecific {
                application_id: "rauncher".to_string(),
                ..Default::default()
            },
            ..Default::default()
        })
        .theme(app_theme)
        .run()
}
