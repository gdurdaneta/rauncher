use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Configuración completa del lanzador
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub window: WindowConfig,
    pub colors: ColorConfig,
    pub font: FontConfig,
    pub behavior: BehaviorConfig,
    pub search: SearchConfig,
}

/// Configuración de la ventana
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    pub width: f32,
    pub height: f32,
    pub border_radius: f32,
    pub item_height: f32,
    pub item_spacing: f32,
    pub padding: f32,
}

/// Colores personalizables (formato hex "#RRGGBB" o "#RRGGBBAA")
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorConfig {
    pub background: String,
    pub input_background: String,
    pub input_text: String,
    pub input_placeholder: String,
    pub separator: String,
    pub item_text: String,
    pub item_description: String,
    pub item_hover: String,
    pub item_selected: String,
    pub accent: String,
    pub scrollbar: String,
    pub scrollbar_hover: String,
}

/// Configuración de fuentes
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FontConfig {
    pub size: f32,
    pub input_size: f32,
    pub description_size: f32,
}

/// Configuración de comportamiento
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BehaviorConfig {
    pub max_results: usize,
    pub show_description: bool,
    pub close_on_launch: bool,
    pub placeholder: String,
    /// Si se especifica, los comandos (ej: "ls /home") se abren en este terminal.
    /// Ejemplo: "blackbox-terminal" o "blackbox"
    pub command_terminal: Option<String>,
    /// Detectar tema oscuro/claro según COLORFGBG o preferencias del sistema
    pub theme_auto: bool,
}

/// Configuración de búsqueda
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchConfig {
    pub extra_directories: Vec<String>,
    pub exclude_patterns: Vec<String>,
    pub include_terminal_apps: bool,
    /// Cache de desktop entries: segundos de validez (0 = desactivado)
    pub entries_cache_seconds: u64,
    /// Alias: "alias" -> "comando o URL"
    #[serde(default)]
    pub aliases: HashMap<String, String>,
    /// URL para búsqueda web (? algo). {} = término buscado
    pub web_search_url: String,
    /// Habilitar búsqueda de archivos con fd (debe estar instalado)
    pub file_search: bool,
    /// Directorios para fd (vacío = $HOME)
    pub file_search_dirs: Vec<String>,
    /// Máximo de archivos en resultados
    pub file_search_max: usize,
}

// ─── Defaults ───────────────────────────────────────────────────────────────

impl Default for Config {
    fn default() -> Self {
        Self {
            window: WindowConfig::default(),
            colors: ColorConfig::default(),
            font: FontConfig::default(),
            behavior: BehaviorConfig::default(),
            search: SearchConfig::default(),
        }
    }
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 680.0,
            height: 700.0,
            border_radius: 14.0,
            item_height: 48.0,
            item_spacing: 0.0,
            padding: 0.0,
        }
    }
}

impl Default for ColorConfig {
    fn default() -> Self {
        Self {
            background: "#1e1e2ef2".into(),
            input_background: "#1e1e2e00".into(), // transparente, se funde con el fondo
            input_text: "#cdd6f4".into(),
            input_placeholder: "#585b70".into(),
            separator: "#313244".into(),
            item_text: "#cdd6f4".into(),
            item_description: "#6c7086".into(),
            item_hover: "#313244aa".into(),
            item_selected: "#45475a".into(),
            accent: "#cba6f7".into(),
            scrollbar: "#45475a".into(),
            scrollbar_hover: "#585b70".into(),
        }
    }
}

impl Default for FontConfig {
    fn default() -> Self {
        Self {
            size: 15.0,
            input_size: 22.0,
            description_size: 12.0,
        }
    }
}

impl Default for BehaviorConfig {
    fn default() -> Self {
        Self {
            max_results: 7,
            show_description: true,
            close_on_launch: true,
            placeholder: "Buscar...".into(),
            command_terminal: Some("blackbox-terminal".into()),
            theme_auto: true,
        }
    }
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            extra_directories: vec![],
            exclude_patterns: vec![],
            include_terminal_apps: false,
            entries_cache_seconds: 300,
            aliases: {
                let mut m = HashMap::new();
                m.insert("g".into(), "https://google.com".into());
                m.insert("yt".into(), "https://youtube.com".into());
                m
            },
            web_search_url: "https://www.google.com/search?q={}".into(),
            file_search: true,
            file_search_dirs: vec![],
            file_search_max: 5,
        }
    }
}

// ─── Helpers ────────────────────────────────────────────────────────────────

impl Config {
    /// Carga la configuración desde el archivo TOML.
    /// Si no existe, crea uno con los valores por defecto.
    pub fn load() -> Self {
        let config_path = Self::config_path();

        if config_path.exists() {
            match std::fs::read_to_string(&config_path) {
                Ok(contents) => match toml::from_str::<Config>(&contents) {
                    Ok(config) => {
                        log::info!("Configuración cargada desde {:?}", config_path);
                        return config;
                    }
                    Err(e) => {
                        log::warn!("Error al parsear config: {}. Usando valores por defecto.", e);
                    }
                },
                Err(e) => {
                    log::warn!("Error al leer config: {}. Usando valores por defecto.", e);
                }
            }
        } else {
            let config = Config::default();
            config.save();
            log::info!("Configuración por defecto creada en {:?}", config_path);
            return config;
        }

        Config::default()
    }

    /// Guarda la configuración actual al archivo TOML.
    pub fn save(&self) {
        let config_path = Self::config_path();

        if let Some(parent) = config_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        match toml::to_string_pretty(self) {
            Ok(contents) => {
                if let Err(e) = std::fs::write(&config_path, contents) {
                    log::error!("Error al escribir config: {}", e);
                }
            }
            Err(e) => {
                log::error!("Error al serializar config: {}", e);
            }
        }
    }

    /// Ruta del archivo de configuración.
    pub fn config_path() -> PathBuf {
        let mut path = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        path.push("rauncher");
        path.push("config.toml");
        path
    }
}

/// Parsea un color hex como "#RRGGBB" o "#RRGGBBAA" a iced::Color.
pub fn parse_hex_color(hex: &str) -> iced::Color {
    let hex = hex.trim_start_matches('#');

    let (r, g, b, a) = match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0);
            let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0);
            let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0);
            (r, g, b, 255u8)
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0);
            let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0);
            let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0);
            let a = u8::from_str_radix(&hex[6..8], 16).unwrap_or(255);
            (r, g, b, a)
        }
        _ => (0, 0, 0, 255),
    };

    iced::Color::from_rgba8(r, g, b, a as f32 / 255.0)
}
