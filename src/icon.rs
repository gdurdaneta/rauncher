use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::collections::HashMap;
use std::sync::OnceLock;

static ICON_CACHE: OnceLock<Mutex<HashMap<String, Option<PathBuf>>>> = OnceLock::new();

fn icon_cache() -> &'static Mutex<HashMap<String, Option<PathBuf>>> {
    ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Tamaños de icono a buscar, en orden de preferencia (de mayor a menor).
const ICON_SIZES: &[&str] = &["128x128", "96x96", "64x64", "48x48", "scalable", "256x256"];

/// Extensiones de archivo soportadas, en orden de preferencia.
const ICON_EXTENSIONS: &[&str] = &["png", "svg", "xpm"];

/// Temas de iconos comunes a buscar, en orden de prioridad.
const ICON_THEMES: &[&str] = &[
    "hicolor",
    "Adwaita",
    "Papirus",
    "Papirus-Dark",
    "Pop",
    "breeze",
    "elementary",
    "Humanity",
    "gnome",
];

/// Resuelve el nombre de un icono a una ruta de archivo real.
///
/// El campo `Icon` de un .desktop puede ser:
/// - Una ruta absoluta (e.g., `/usr/share/pixmaps/firefox.png`)
/// - Un nombre de icono del tema (e.g., `firefox`, `org.gnome.Calculator`)
pub fn resolve_icon(icon_name: &str) -> Option<PathBuf> {
    if icon_name.is_empty() {
        return None;
    }

    if let Ok(cache) = icon_cache().lock() {
        if let Some(cached) = cache.get(icon_name) {
            return cached.clone();
        }
    }

    let result = resolve_icon_impl(icon_name);

    if let Ok(mut cache) = icon_cache().lock() {
        cache.insert(icon_name.to_string(), result.clone());
    }
    result
}

fn resolve_icon_impl(icon_name: &str) -> Option<PathBuf> {
    // Si ya es una ruta absoluta, verificar que exista
    let as_path = Path::new(icon_name);
    if as_path.is_absolute() {
        return as_path.exists().then(|| as_path.to_path_buf());
    }

    // Buscar en pixmaps (muchas apps dejan su icono aquí)
    if let Some(found) = search_in_dir(Path::new("/usr/share/pixmaps"), icon_name) {
        return Some(found);
    }

    // Buscar en los temas de iconos del sistema
    let icon_base_dirs = get_icon_base_dirs();

    for base_dir in &icon_base_dirs {
        for theme in ICON_THEMES {
            let theme_dir = base_dir.join(theme);
            if !theme_dir.exists() {
                continue;
            }

            for size in ICON_SIZES {
                let apps_dir = theme_dir.join(size).join("apps");
                if let Some(found) = search_in_dir(&apps_dir, icon_name) {
                    return Some(found);
                }

                // Algunos temas usan "categories" o "mimetypes"
                let categories_dir = theme_dir.join(size).join("categories");
                if let Some(found) = search_in_dir(&categories_dir, icon_name) {
                    return Some(found);
                }
            }
        }
    }

    // Buscar en exports de Flatpak
    let flatpak_icon_dirs = [
        PathBuf::from("/var/lib/flatpak/exports/share/icons"),
    ];

    for base in &flatpak_icon_dirs {
        for theme in ICON_THEMES {
            let theme_dir = base.join(theme);
            if !theme_dir.exists() {
                continue;
            }
            for size in ICON_SIZES {
                let apps_dir = theme_dir.join(size).join("apps");
                if let Some(found) = search_in_dir(&apps_dir, icon_name) {
                    return Some(found);
                }
            }
        }
    }

    // Buscar en exports de Flatpak del usuario (~/.local/share/flatpak/exports/share/icons)
    if let Some(data_dir) = dirs::data_dir() {
        let user_flatpak = data_dir.join("flatpak/exports/share/icons");

        for theme in ICON_THEMES {
            let theme_dir = user_flatpak.join(theme);
            if !theme_dir.exists() {
                continue;
            }
            for size in ICON_SIZES {
                let apps_dir = theme_dir.join(size).join("apps");
                if let Some(found) = search_in_dir(&apps_dir, icon_name) {
                    return Some(found);
                }
            }
        }
    }

    None
}

/// Busca un icono por nombre en un directorio específico.
fn search_in_dir(dir: &Path, icon_name: &str) -> Option<PathBuf> {
    if !dir.exists() {
        return None;
    }

    // Primero intentar con extensiones conocidas
    for ext in ICON_EXTENSIONS {
        let candidate = dir.join(format!("{}.{}", icon_name, ext));
        if candidate.exists() {
            return Some(candidate);
        }
    }

    // Si el nombre ya tiene extensión, probar directamente
    let direct = dir.join(icon_name);
    if direct.exists() {
        return Some(direct);
    }

    None
}

/// Obtiene los directorios base donde buscar temas de iconos.
fn get_icon_base_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/icons"),
        PathBuf::from("/usr/local/share/icons"),
    ];

    // Directorio de iconos del usuario
    if let Some(data_dir) = dirs::data_dir() {
        dirs.push(data_dir.join("icons"));
    }

    // Home icons
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".icons"));
    }

    dirs
}

/// Determina si un archivo de icono es SVG.
pub fn is_svg(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("svg"))
        .unwrap_or(false)
}
