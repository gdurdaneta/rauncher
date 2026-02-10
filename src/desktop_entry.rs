use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::icon;

/// Representa una entrada .desktop parseada.
#[derive(Debug, Clone)]
pub struct DesktopEntry {
    /// Nombre para mostrar de la aplicación
    pub name: String,
    /// Nombre genérico (ej: "Editor de texto")
    pub generic_name: Option<String>,
    /// Descripción / comentario
    pub comment: Option<String>,
    /// Comando a ejecutar
    pub exec: String,
    /// Nombre del ícono (campo original del .desktop)
    pub icon_name: Option<String>,
    /// Ruta resuelta al archivo de icono (PNG/SVG)
    pub icon_path: Option<PathBuf>,
    /// Categorías de la aplicación
    pub categories: Vec<String>,
    /// Si la app necesita terminal
    pub terminal: bool,
    /// Si la app no debería mostrarse
    pub no_display: bool,
    /// Si la app está oculta
    pub hidden: bool,
    /// Palabras clave para búsqueda
    pub keywords: Vec<String>,
    /// WM Class para identificar ventanas abiertas
    pub startup_wm_class: Option<String>,
}

impl DesktopEntry {
    /// Parsea un archivo .desktop y devuelve una DesktopEntry.
    pub fn from_file(path: &Path) -> Option<Self> {
        let content = std::fs::read_to_string(path).ok()?;
        Self::parse(&content)
    }

    /// Parsea el contenido de un archivo .desktop.
    fn parse(content: &str) -> Option<Self> {
        let mut in_desktop_entry = false;
        let mut fields: HashMap<String, String> = HashMap::new();

        for line in content.lines() {
            let line = line.trim();

            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            if line.starts_with('[') {
                in_desktop_entry = line == "[Desktop Entry]";
                continue;
            }

            if !in_desktop_entry {
                continue;
            }

            if let Some((key, value)) = line.split_once('=') {
                fields.insert(key.trim().to_string(), value.trim().to_string());
            }
        }

        let entry_type = fields.get("Type")?;
        if entry_type != "Application" {
            return None;
        }

        let name = fields.get("Name")?.clone();
        if name.is_empty() {
            return None;
        }

        let exec = fields.get("Exec")?.clone();
        if exec.is_empty() {
            return None;
        }

        let icon_name = fields.get("Icon").cloned();
        let icon_path = icon_name.as_deref().and_then(icon::resolve_icon);

        Some(DesktopEntry {
            name,
            generic_name: fields.get("GenericName").cloned(),
            comment: fields.get("Comment").cloned(),
            exec,
            icon_name,
            icon_path,
            categories: fields
                .get("Categories")
                .map(|c| {
                    c.split(';')
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .collect()
                })
                .unwrap_or_default(),
            terminal: fields
                .get("Terminal")
                .map(|v| v.to_lowercase() == "true")
                .unwrap_or(false),
            no_display: fields
                .get("NoDisplay")
                .map(|v| v.to_lowercase() == "true")
                .unwrap_or(false),
            hidden: fields
                .get("Hidden")
                .map(|v| v.to_lowercase() == "true")
                .unwrap_or(false),
            keywords: fields
                .get("Keywords")
                .map(|k| {
                    k.split(';')
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .collect()
                })
                .unwrap_or_default(),
            startup_wm_class: fields.get("StartupWMClass").cloned(),
        })
    }

    /// Devuelve el comando limpio sin los placeholders de freedesktop.
    pub fn exec_command(&self) -> String {
        let mut cmd = self.exec.clone();
        for placeholder in &[
            "%f", "%F", "%u", "%U", "%d", "%D", "%n", "%N", "%i", "%c", "%k", "%v", "%m",
        ] {
            cmd = cmd.replace(placeholder, "");
        }
        cmd.trim().to_string()
    }

    /// Texto combinado para búsqueda.
    pub fn search_text(&self) -> String {
        let mut parts = vec![self.name.clone()];

        if let Some(ref gn) = self.generic_name {
            parts.push(gn.clone());
        }
        if let Some(ref comment) = self.comment {
            parts.push(comment.clone());
        }
        for kw in &self.keywords {
            parts.push(kw.clone());
        }
        for cat in &self.categories {
            parts.push(cat.clone());
        }

        parts.join(" ")
    }
}

/// Escanea los directorios estándar de aplicaciones y devuelve todas las entradas válidas.
pub fn scan_desktop_entries(
    extra_dirs: &[String],
    exclude_patterns: &[String],
    include_terminal: bool,
) -> Vec<DesktopEntry> {
    let mut search_dirs: Vec<PathBuf> = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
    ];

    // Directorio del usuario (~/.local/share/applications)
    if let Some(data_dir) = dirs::data_dir() {
        search_dirs.push(data_dir.join("applications"));
    }

    // Flatpak sistema (/var/lib/flatpak/exports/share/applications)
    search_dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));

    // Flatpak usuario (~/.local/share/flatpak/exports/share/applications)
    if let Some(data_dir) = dirs::data_dir() {
        search_dirs.push(data_dir.join("flatpak/exports/share/applications"));
    }

    // Snap (/var/lib/snapd/desktop/applications)
    search_dirs.push(PathBuf::from("/var/lib/snapd/desktop/applications"));

    // Snap alternativo (/snap/*/current/meta/gui/ — escanear todos los snaps)
    if let Ok(snap_dir) = std::fs::read_dir("/snap") {
        for entry in snap_dir.flatten() {
            let gui_dir = entry.path().join("current/meta/gui");
            if gui_dir.exists() {
                search_dirs.push(gui_dir);
            }
        }
    }

    // Directorios extra del usuario
    for extra in extra_dirs {
        search_dirs.push(PathBuf::from(extra));
    }

    log::info!("Escaneando {} directorios de aplicaciones...", search_dirs.len());
    for dir in &search_dirs {
        if dir.exists() {
            log::info!("  [OK] {:?}", dir);
        }
    }

    let mut entries: Vec<DesktopEntry> = Vec::new();
    let mut seen_names: HashMap<String, usize> = HashMap::new();

    for dir in &search_dirs {
        if !dir.exists() {
            continue;
        }

        let read_dir = match std::fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(_) => continue,
        };

        for entry in read_dir.flatten() {
            let path = entry.path();

            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }

            if let Some(desktop_entry) = DesktopEntry::from_file(&path) {
                if desktop_entry.no_display || desktop_entry.hidden {
                    continue;
                }

                if !include_terminal && desktop_entry.terminal {
                    continue;
                }

                let should_exclude = exclude_patterns.iter().any(|pattern| {
                    desktop_entry
                        .name
                        .to_lowercase()
                        .contains(&pattern.to_lowercase())
                        || desktop_entry
                            .exec
                            .to_lowercase()
                            .contains(&pattern.to_lowercase())
                });

                if should_exclude {
                    continue;
                }

                let name_lower = desktop_entry.name.to_lowercase();
                if let Some(idx) = seen_names.get(&name_lower) {
                    entries[*idx] = desktop_entry;
                } else {
                    seen_names.insert(name_lower, entries.len());
                    entries.push(desktop_entry);
                }
            }
        }
    }

    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

    let with_icons = entries.iter().filter(|e| e.icon_path.is_some()).count();
    log::info!(
        "Total: {} apps, {} con icono resuelto",
        entries.len(),
        with_icons,
    );

    entries
}
