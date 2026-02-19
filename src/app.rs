use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;

use iced::keyboard;
use iced::widget::{
    button, column, container, image, row, scrollable, svg, text, text_input, Column, Space,
};
use iced::widget::operation;
use iced::window;
use iced::{Alignment, Color, Element, Fill, Subscription, Task, Theme};
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::desktop_entry::{scan_desktop_entries, DesktopEntry};
use crate::history::{self, HistoryEntry};
use crate::icon::is_svg;
use crate::search::SearchEngine;
use crate::theme::{
    accent_text_style, description_text_style, main_container_style,
    scrollbar_style, search_input_style, separator_style, ThemeColors,
};
use crate::window_manager::{self, HyprWindow};

const ICON_SIZE: f32 = 32.0;
const SEARCH_BAR_HEIGHT: f32 = 76.0;
const WINDOW_TITLE: &str = "Rauncher";

// ─── Items unificados para la lista de resultados ───────────────────────────

/// Tipo de resultado en la lista.
#[derive(Debug, Clone)]
pub enum LaunchItem {
    App {
        entry_index: usize,
        is_running: bool,
    },
    Window {
        title: String,
        class: String,
        address: String,
        icon_path: Option<PathBuf>,
    },
    Command { exec: String },
    /// Calculadora: = 2+2
    Calculator { expr: String, result: String },
    /// Búsqueda web: ? algo
    WebSearch { query: String, url: String },
    /// Alias configurado: g → google.com
    Alias { alias: String, target: String },
    /// Archivo encontrado con fd
    File { path: PathBuf, name: String },
}

// ─── Estado ─────────────────────────────────────────────────────────────────

pub struct App {
    config: Config,
    colors: ThemeColors,
    entries: Vec<DesktopEntry>,
    search_engine: SearchEngine,
    query: String,
    /// Items para mostrar (apps + ventanas + comando)
    items: Vec<LaunchItem>,
    selected_index: usize,
    running_apps: HashSet<String>,
    hypr_windows: Vec<HyprWindow>,
    on_hyprland: bool,
    last_refresh: Option<Instant>,
    launch_history: VecDeque<HistoryEntry>,
    /// Si el foco está en el input de búsqueda; evita duplicar con AppendToQuery al escribir.
    search_input_focused: bool,
}

// ─── Mensajes ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub enum Message {
    QueryChanged(String),
    /// Caracteres tecleados cuando el foco no está en el input (p.ej. tras usar flechas)
    AppendToQuery(String),
    Launch(usize),
    Submit,
    KeyPressed(keyboard::Key, keyboard::Modifiers),
    Escape,
}

fn item_to_history(item: &LaunchItem, entries: &[DesktopEntry]) -> Option<(String, String, bool)> {
    match item {
        LaunchItem::App { entry_index, .. } => {
            let e = entries.get(*entry_index)?;
            Some((e.name.clone(), e.exec_command(), true))
        }
        LaunchItem::Command { exec } if !exec.trim().is_empty() => {
            Some((exec.clone(), exec.clone(), false))
        }
        LaunchItem::Alias { alias, target } => Some((alias.clone(), target.clone(), false)),
        LaunchItem::WebSearch { query, url } => Some((query.clone(), url.clone(), false)),
        _ => None,
    }
}

fn run_fd_search(query: &str, dirs: &[String], max: usize) -> Vec<(PathBuf, String)> {
    let output = std::process::Command::new("fd")
        .args(["--type", "f", "--max-results", &max.to_string(), query])
        .args(dirs)
        .output();
    let mut results = Vec::new();
    if let Ok(o) = output {
        if o.status.success() {
            for line in std::str::from_utf8(&o.stdout).unwrap_or("").lines() {
                let p = PathBuf::from(line.trim());
                if let Some(name) = p.file_name().and_then(|n| n.to_str()).map(String::from) {
                    results.push((p, name));
                }
            }
        }
    }
    results
}

// ─── Implementación ─────────────────────────────────────────────────────────

impl App {
    pub fn new() -> (Self, Task<Message>) {
        let config = Config::load();
        let colors = ThemeColors::from_config(&config);
        let on_hyprland = window_manager::is_hyprland();

        let entries = scan_desktop_entries(
            &config.search.extra_directories,
            &config.search.exclude_patterns,
            config.search.include_terminal_apps,
        );

        let search_engine = SearchEngine::new();
        log::info!("Se encontraron {} aplicaciones.", entries.len());

        let running_apps = window_manager::get_running_apps();
        let hypr_windows = if on_hyprland {
            window_manager::get_hyprland_windows()
        } else {
            Vec::new()
        };

        if on_hyprland {
            window_manager::setup_hyprland_float_fallback(
                config.window.width as u32,
                SEARCH_BAR_HEIGHT as u32,
            );
        }

        let app = Self {
            config,
            colors,
            entries,
            search_engine,
            query: String::new(),
            items: Vec::new(),
            selected_index: 0,
            running_apps,
            hypr_windows,
            on_hyprland,
            last_refresh: Some(Instant::now()),
            launch_history: history::load(),
            search_input_focused: true,
        };

        let focus_task = operation::focus("search-input");
        (app, focus_task)
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Construye la lista unificada de items.
    fn build_items(&self) -> Vec<LaunchItem> {
        let query = self.query.trim();
        if query.is_empty() {
            return Vec::new();
        }
        let query_lower = query.to_lowercase();
        let mut items = Vec::new();

        // ─── Alias (ej: g → google.com) ────────────────────────────────────
        if let Some(target) = self.config.search.aliases.get(&query_lower) {
            items.push(LaunchItem::Alias {
                alias: query.to_string(),
                target: target.clone(),
            });
        }

        // ─── Calculadora (= 2+2) ───────────────────────────────────────────
        if query.starts_with('=') {
            let expr = query[1..].trim();
            if !expr.is_empty() {
                if let Ok(v) = meval::eval_str(expr) {
                    items.push(LaunchItem::Calculator {
                        expr: expr.to_string(),
                        result: format!("{}", v),
                    });
                }
            }
        }

        // ─── Búsqueda web (? algo) ──────────────────────────────────────────
        if query.starts_with('?') {
            let q = query[1..].trim();
            if !q.is_empty() {
                let url = self
                    .config
                    .search
                    .web_search_url
                    .replace("{}", &urlencoding::encode(q));
                items.push(LaunchItem::WebSearch {
                    query: q.to_string(),
                    url: url.clone(),
                });
            }
        }

        // ─── Ventanas abiertas ──────────────────────────────────────────────
        let mut window_items: Vec<LaunchItem> = Vec::new();
        if self.on_hyprland {
            let matching_windows: Vec<&HyprWindow> = self
                .hypr_windows
                .iter()
                .filter(|w| {
                    w.title.to_lowercase().contains(&query_lower)
                        || w.class.to_lowercase().contains(&query_lower)
                })
                .collect();

            for win in matching_windows.iter().take(5) {
                window_items.push(LaunchItem::Window {
                    title: win.title.clone(),
                    class: win.class.clone(),
                    address: win.address.clone(),
                    icon_path: win.icon_path.clone(),
                });
            }
        }

        // ─── Apps (saltear si es calculadora, web o alias exacto) ──────────
        let show_apps = !query.starts_with('=') && !query.starts_with('?');
        let app_results = if show_apps {
            let max_apps = if !window_items.is_empty() {
                self.config.behavior.max_results.min(5)
            } else {
                self.config.behavior.max_results
            };
            let mut results = self.search_engine.search(query, &self.entries, max_apps);
            // Priorizar apps del historial
            results.sort_by(|a, b| {
                let a_in_history = self.launch_history.iter().any(|h| {
                    h.is_app && self.entries[a.index].name.to_lowercase() == h.key.to_lowercase()
                });
                let b_in_history = self.launch_history.iter().any(|h| {
                    h.is_app && self.entries[b.index].name.to_lowercase() == h.key.to_lowercase()
                });
                match (a_in_history, b_in_history) {
                    (true, false) => std::cmp::Ordering::Less,
                    (false, true) => std::cmp::Ordering::Greater,
                    _ => b.score.cmp(&a.score),
                }
            });
            results
        } else {
            Vec::new()
        };

        for result in &app_results {
            let entry = &self.entries[result.index];
            let is_running = window_manager::is_app_running(
                &entry.exec,
                &entry.name,
                entry.startup_wm_class.as_deref(),
                &self.running_apps,
            );
            items.push(LaunchItem::App {
                entry_index: result.index,
                is_running,
            });
        }

        // ─── Agregar ventanas ─────────────────────────────────────────────
        items.extend(window_items);

        // ─── Búsqueda de archivos (fd) ────────────────────────────────────
        if show_apps && self.config.search.file_search && query.len() >= 2 {
            let dirs: Vec<String> = if self.config.search.file_search_dirs.is_empty() {
                vec![std::env::var("HOME").unwrap_or_else(|_| ".".into())]
            } else {
                self.config.search.file_search_dirs.clone()
            };
            for (path, name) in run_fd_search(query, &dirs, self.config.search.file_search_max) {
                items.push(LaunchItem::File {
                    path,
                    name,
                });
            }
        }

        // ─── Comando directo ──────────────────────────────────────────────
        if show_apps && app_results.len() <= 3 && !query.starts_with('=') && !query.starts_with('?') {
            items.push(LaunchItem::Command {
                exec: query.to_string(),
            });
        }

        items
    }

    fn target_height(&self) -> f32 {
        if self.query.is_empty() {
            SEARCH_BAR_HEIGHT
        } else if self.items.is_empty() {
            SEARCH_BAR_HEIGHT + 1.0 + 56.0
        } else {
            // Contar items + headers de sección
            let has_apps = self.items.iter().any(|i| matches!(i, LaunchItem::App { .. }));
            let has_windows = self.items.iter().any(|i| matches!(i, LaunchItem::Window { .. }));
            let has_cmd = self.items.iter().any(|i| matches!(i, LaunchItem::Command { .. }));
            let has_calc = self.items.iter().any(|i| matches!(i, LaunchItem::Calculator { .. }));
            let has_web = self.items.iter().any(|i| matches!(i, LaunchItem::WebSearch { .. }));
            let has_alias = self.items.iter().any(|i| matches!(i, LaunchItem::Alias { .. }));
            let has_files = self.items.iter().any(|i| matches!(i, LaunchItem::File { .. }));
            let section_count = [has_apps, has_windows, has_cmd, has_calc, has_web, has_alias, has_files]
                .iter()
                .filter(|&&x| x)
                .count();

            let item_height = 52.0;
            let header_height = 28.0;
            let items_height = self.items.len() as f32 * item_height
                + section_count as f32 * header_height
                + 16.0;
            let total = SEARCH_BAR_HEIGHT + 1.0 + items_height;
            total.min(self.config.window.height)
        }
    }

    fn refresh_items_and_resize(&mut self) -> Task<Message> {
        let throttle = Duration::from_millis(80);
        let should_refresh = self.last_refresh.map_or(true, |t| t.elapsed() >= throttle);
        if should_refresh {
            self.running_apps = window_manager::get_running_apps();
            if self.on_hyprland {
                self.hypr_windows = window_manager::get_hyprland_windows();
            }
            self.last_refresh = Some(Instant::now());
        }
        self.items = self.build_items();
        self.selected_index = 0;
        self.resize_window()
    }

    fn resize_window(&self) -> Task<Message> {
        let width = self.config.window.width;
        let height = self.target_height();

        if self.on_hyprland {
            window_manager::resize_hyprland(width as u32, height as u32);
        }

        window::latest()
            .and_then(move |id| window::resize(id, iced::Size::new(width, height)))
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::QueryChanged(query) => {
                self.search_input_focused = true;
                self.query = query;
                self.refresh_items_and_resize()
            }
            Message::AppendToQuery(s) => {
                // Solo añadir si el foco no está en el input (p. ej. tras navegar con flechas).
                // Así evitamos duplicar caracteres y cierres inesperados al escribir.
                if !self.search_input_focused && !s.chars().any(|c| c.is_control()) {
                    self.query.push_str(&s);
                    self.refresh_items_and_resize()
                } else {
                    Task::none()
                }
            }

            Message::Submit => {
                if !self.items.is_empty() {
                    let idx = self.selected_index;
                    return self.update(Message::Launch(idx));
                }
                Task::none()
            }

            Message::Launch(item_index) => {
                if let Some(item) = self.items.get(item_index).cloned() {
                    Self::debug_log(&format!("Launch: {:?}", item));
                    if let Some((key, exec, is_app)) = item_to_history(&item, &self.entries) {
                        history::record(&mut self.launch_history, key, exec, is_app);
                    }
                    self.execute_item(&item);
                }
                if self.config.behavior.close_on_launch {
                    iced::exit()
                } else {
                    Task::none()
                }
            }

            Message::KeyPressed(key, _modifiers) => {
                self.search_input_focused = false; // Navegación = foco en la lista
                match key {
                    keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                        if !self.items.is_empty() {
                            self.selected_index =
                                (self.selected_index + 1).min(self.items.len() - 1);
                        }
                        Task::none()
                    }
                    keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
                        self.selected_index = self.selected_index.saturating_sub(1);
                        Task::none()
                    }
                    keyboard::Key::Named(keyboard::key::Named::Tab) => {
                        if !self.items.is_empty() {
                            self.selected_index =
                                (self.selected_index + 1) % self.items.len();
                        }
                        Task::none()
                    }
                    keyboard::Key::Named(keyboard::key::Named::Home) => {
                        self.selected_index = 0;
                        Task::none()
                    }
                    keyboard::Key::Named(keyboard::key::Named::End) => {
                        self.selected_index = self.items.len().saturating_sub(1);
                        Task::none()
                    }
                    keyboard::Key::Named(keyboard::key::Named::PageDown) => {
                        if !self.items.is_empty() {
                            let jump = 5.min(self.items.len() - 1);
                            self.selected_index =
                                (self.selected_index + jump).min(self.items.len() - 1);
                        }
                        Task::none()
                    }
                    keyboard::Key::Named(keyboard::key::Named::PageUp) => {
                        self.selected_index = self.selected_index.saturating_sub(5);
                        Task::none()
                    }
                    _ => Task::none(),
                }
            }

            Message::Escape => {
                // Primero limpiar la búsqueda; si ya está vacía, cerrar
                if self.query.is_empty() {
                    iced::exit()
                } else {
                    self.query.clear();
                    self.items.clear();
                    self.selected_index = 0;
                    self.resize_window()
                }
            }
        }
    }

    /// Escribe log directo a archivo para debug (env_logger no hace flush antes de exit).
    fn debug_log(msg: &str) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("/tmp/rauncher-action.log")
        {
            let _ = writeln!(f, "{}", msg);
            let _ = f.flush();
        }
    }

    /// Ejecuta un item según su tipo.
    fn execute_item(&self, item: &LaunchItem) {
        match item {
            LaunchItem::App { entry_index, .. } => {
                let entry = &self.entries[*entry_index];
                Self::debug_log(&format!("LAUNCH App: name='{}'", entry.name));
                self.spawn_argv(&entry.exec_argv());
            }
            LaunchItem::Window { title, address, .. } => {
                Self::debug_log(&format!("LAUNCH Window: '{}'", title));
                window_manager::focus_window_by_address(address);
            }
            LaunchItem::Command { exec } => {
                Self::debug_log(&format!("LAUNCH Command: {}", exec));
                if let Some(ref term) = self.config.behavior.command_terminal {
                    self.spawn_command_in_terminal(term, exec);
                } else {
                    self.spawn_command(exec);
                }
            }
            LaunchItem::Calculator { result, .. } => {
                if let Err(e) = arboard::Clipboard::new().and_then(|mut c| c.set_text(result)) {
                    log::warn!("No se pudo copiar al portapapeles: {}", e);
                }
            }
            LaunchItem::WebSearch { url, .. } => {
                let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
            }
            LaunchItem::Alias { target, .. } => {
                if target.starts_with("http") {
                    let _ = std::process::Command::new("xdg-open").arg(target).spawn();
                } else {
                    if let Some(ref term) = self.config.behavior.command_terminal {
                        self.spawn_command_in_terminal(term, target);
                    } else {
                        self.spawn_command(target);
                    }
                }
            }
            LaunchItem::File { path, .. } => {
                let _ = std::process::Command::new("xdg-open").arg(path).spawn();
            }
        }
    }

    fn spawn_command(&self, cmd: &str) {
        let parts: Vec<&str> = cmd.split_whitespace().collect();
        if parts.is_empty() {
            return;
        }
        let argv: Vec<String> = parts.iter().map(|s| s.to_string()).collect();
        self.spawn_argv(&argv);
    }

    /// Lanza un proceso con argv ya parseado (para .desktop con rutas con espacios).
    fn spawn_argv(&self, argv: &[String]) {
        if argv.is_empty() {
            return;
        }
        let program = &argv[0];
        let args = &argv[1..];

        match std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(_) => log::info!("Lanzado: {}", argv.join(" ")),
            Err(e) => log::error!("Error al lanzar '{}': {}", argv.join(" "), e),
        }
    }

    /// Abre el comando en el terminal configurado (ej: Blackbox).
    /// Usa bash -c 'cmd; exec bash' para que la ventana permanezca abierta.
    fn spawn_command_in_terminal(&self, terminal: &str, cmd: &str) {
        if cmd.trim().is_empty() {
            return;
        }
        // bash -c 'cmd; exec bash' asegura que el terminal se quede abierto
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
        let base = std::path::Path::new(&shell)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("bash");
        let wrapped = format!("{} -c '{}; exec {}'", base, cmd.trim().replace('\'', "'\\''"), base);
        let result = std::process::Command::new(terminal)
            .args(["-c", &wrapped])
            .spawn();
        match result {
            Ok(_) => log::info!("Comando en {}: {}", terminal, cmd),
            Err(e) => {
                log::error!("Error al abrir en {}: {}", terminal, e);
                let alt = if terminal == "blackbox-terminal" {
                    "blackbox"
                } else if terminal == "blackbox" {
                    "blackbox-terminal"
                } else {
                    terminal
                };
                if alt != terminal {
                    let wrapped2 = format!("{} -c '{}; exec {}'", base, cmd.trim().replace('\'', "'\\''"), base);
                    if std::process::Command::new(alt)
                        .args(["-c", &wrapped2])
                        .spawn()
                        .is_ok()
                    {
                        log::info!("Comando lanzado en {} (alternativo)", alt);
                        return;
                    }
                }
                self.spawn_command(cmd);
            }
        }
    }

    // ─── Vista ──────────────────────────────────────────────────────────────

    pub fn view(&self) -> Element<'_, Message> {
        let border_radius = self.config.window.border_radius;
        let has_items = !self.items.is_empty();
        let has_query = !self.query.is_empty();

        // ─── Barra de búsqueda ────────────────────────────────────────────
        let search_icon = text("\u{1F50D}")
            .size(self.config.font.input_size * 0.85)
            .style(accent_text_style(&self.colors));

        let search_field = text_input(
            &self.config.behavior.placeholder,
            &self.query,
        )
        .id("search-input")
        .on_input(Message::QueryChanged)
        .on_submit(Message::Submit)
        .padding([12, 8])
        .size(self.config.font.input_size)
        .style(search_input_style(&self.colors));

        let search_row = row![search_icon, search_field]
            .spacing(12)
            .align_y(Alignment::Center)
            .padding([18, 20]);

        // ─── Contenido ───────────────────────────────────────────────────
        let content: Element<'_, Message> = if has_items {
            let separator = container(Space::new())
                .width(Fill)
                .height(1)
                .style(separator_style(&self.colors));

            let results_column = self.build_results_view();

            let results_list = scrollable(results_column)
                .style(scrollbar_style(&self.colors))
                .height(Fill);

            column![search_row, separator, results_list].into()
        } else if has_query {
            let separator = container(Space::new())
                .width(Fill)
                .height(1)
                .style(separator_style(&self.colors));

            let no_results = container(
                text("Sin resultados")
                    .size(self.config.font.size)
                    .style(description_text_style(&self.colors)),
            )
            .center_x(Fill)
            .padding([20, 0]);

            column![search_row, separator, no_results].into()
        } else {
            column![search_row].into()
        };

        container(content)
            .width(Fill)
            .height(Fill)
            .style(main_container_style(&self.colors, border_radius))
            .into()
    }

    /// Construye la columna de resultados con headers de sección.
    fn build_results_view(&self) -> Column<'_, Message> {
        let mut col = Column::new().spacing(2).padding([4, 8]);
        // Separar items por tipo
        let apps: Vec<(usize, &LaunchItem)> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i, LaunchItem::App { .. }))
            .collect();

        let windows: Vec<(usize, &LaunchItem)> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i, LaunchItem::Window { .. }))
            .collect();

        let commands: Vec<(usize, &LaunchItem)> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i, LaunchItem::Command { .. }))
            .collect();

        let calculators: Vec<(usize, &LaunchItem)> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i, LaunchItem::Calculator { .. }))
            .collect();

        let web_searches: Vec<(usize, &LaunchItem)> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i, LaunchItem::WebSearch { .. }))
            .collect();

        let aliases: Vec<(usize, &LaunchItem)> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i, LaunchItem::Alias { .. }))
            .collect();

        let files: Vec<(usize, &LaunchItem)> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i, LaunchItem::File { .. }))
            .collect();

        // ─── Sección: Alias ────────────────────────────────────────────────
        if !aliases.is_empty() {
            col = col.push(self.section_header("Alias"));
            for (idx, item) in &aliases {
                col = col.push(self.view_item(*idx, item));
            }
        }

        // ─── Sección: Calculadora ───────────────────────────────────────────
        if !calculators.is_empty() {
            col = col.push(self.section_header("Calculadora"));
            for (idx, item) in &calculators {
                col = col.push(self.view_item(*idx, item));
            }
        }

        // ─── Sección: Búsqueda web ──────────────────────────────────────────
        if !web_searches.is_empty() {
            col = col.push(self.section_header("Búsqueda web"));
            for (idx, item) in &web_searches {
                col = col.push(self.view_item(*idx, item));
            }
        }

        // ─── Sección: Apps ────────────────────────────────────────────────
        if !apps.is_empty() {
            col = col.push(self.section_header("Apps"));
            for (idx, item) in &apps {
                col = col.push(self.view_item(*idx, item));
            }
        }

        // ─── Sección: Ventanas ────────────────────────────────────────────
        if !windows.is_empty() {
            col = col.push(self.section_header("Ventanas"));
            for (idx, item) in &windows {
                col = col.push(self.view_item(*idx, item));
            }
        }

        // ─── Sección: Archivos ─────────────────────────────────────────────
        if !files.is_empty() {
            col = col.push(self.section_header("Archivos"));
            for (idx, item) in &files {
                col = col.push(self.view_item(*idx, item));
            }
        }

        // ─── Sección: Comando ─────────────────────────────────────────────
        if !commands.is_empty() {
            col = col.push(self.section_header("Comando"));
            for (idx, item) in &commands {
                col = col.push(self.view_item(*idx, item));
            }
        }

        col
    }

    /// Header de sección (ej: "Apps", "Ventanas", "Comando").
    fn section_header<'a>(&'a self, label: &'a str) -> Element<'a, Message> {
        container(
            text(label)
                .size(11.0)
                .style(description_text_style(&self.colors)),
        )
        .padding([4, 12])
        .into()
    }

    /// Renderiza un item individual.
    fn view_item<'a>(&'a self, index: usize, item: &'a LaunchItem) -> Element<'a, Message> {
        let is_selected = index == self.selected_index;
        let border_radius = self.config.window.border_radius;

        let item_content: Element<'_, Message> = match item {
            LaunchItem::App { entry_index, is_running } => {
                let entry = &self.entries[*entry_index];
                let icon = self.make_icon(entry.icon_path.as_ref(), &entry.name);

                let name = text(&entry.name).size(self.config.font.size);
                let txt: Element<'_, Message> = if self.config.behavior.show_description {
                    if let Some(ref comment) = entry.comment {
                        let desc = text(comment)
                            .size(self.config.font.description_size)
                            .style(description_text_style(&self.colors));
                        column![name, desc].spacing(2).into()
                    } else {
                        column![name].into()
                    }
                } else {
                    column![name].into()
                };

                let running_dot: Element<'_, Message> = if *is_running {
                    let dot_color = Color::from_rgb(0.30, 0.85, 0.40);
                    container(Space::new())
                        .width(8)
                        .height(8)
                        .style(move |_: &Theme| container::Style {
                            background: Some(iced::Background::Color(dot_color)),
                            border: iced::Border { radius: 4.0.into(), ..Default::default() },
                            ..Default::default()
                        })
                        .into()
                } else {
                    Space::new().width(0).height(0).into()
                };

                row![icon, Space::new().width(10), txt, Space::new().width(Fill).height(1), running_dot, Space::new().width(8)]
                    .align_y(Alignment::Center)
                    .into()
            }

            LaunchItem::Window { title, icon_path, class, .. } => {
                let icon = self.make_icon(icon_path.as_ref(), class);

                // Truncar título largo
                let display_title = if title.len() > 55 {
                    format!("{}...", &title[..52])
                } else {
                    title.clone()
                };

                let title_text = text(display_title).size(self.config.font.size);

                row![icon, Space::new().width(10), title_text]
                    .align_y(Alignment::Center)
                    .into()
            }

            LaunchItem::Calculator { expr, result } => {
                let calc_icon = container(
                    text("=")
                        .size(ICON_SIZE * 0.6)
                        .style(accent_text_style(&self.colors)),
                )
                .width(ICON_SIZE)
                .height(ICON_SIZE)
                .center_x(ICON_SIZE)
                .center_y(ICON_SIZE)
                .style(|_: &Theme| container::Style {
                    background: Some(iced::Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))),
                    border: iced::Border { radius: 6.0.into(), ..Default::default() },
                    ..Default::default()
                });
                let txt = column![
                    text(expr).size(self.config.font.size),
                    text(result).size(self.config.font.description_size).style(accent_text_style(&self.colors)),
                ]
                .spacing(2);
                row![calc_icon, Space::new().width(10), txt].align_y(Alignment::Center).into()
            }

            LaunchItem::WebSearch { query, url } => {
                let web_icon = container(
                    text("🔍")
                        .size(ICON_SIZE * 0.5)
                        .style(accent_text_style(&self.colors)),
                )
                .width(ICON_SIZE)
                .height(ICON_SIZE)
                .center_x(ICON_SIZE)
                .center_y(ICON_SIZE)
                .style(|_: &Theme| container::Style {
                    background: Some(iced::Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))),
                    border: iced::Border { radius: 6.0.into(), ..Default::default() },
                    ..Default::default()
                });
                let display_url = if url.len() > 50 { format!("{}...", &url[..47]) } else { url.clone() };
                row![
                    web_icon,
                    Space::new().width(10),
                    column![
                        text(format!("Buscar: {}", query)).size(self.config.font.size),
                        text(display_url).size(self.config.font.description_size).style(description_text_style(&self.colors)),
                    ]
                    .spacing(2),
                ]
                .align_y(Alignment::Center)
                .into()
            }

            LaunchItem::Alias { alias, target } => {
                let alias_icon = container(
                    text("⚡")
                        .size(ICON_SIZE * 0.5)
                        .style(accent_text_style(&self.colors)),
                )
                .width(ICON_SIZE)
                .height(ICON_SIZE)
                .center_x(ICON_SIZE)
                .center_y(ICON_SIZE)
                .style(|_: &Theme| container::Style {
                    background: Some(iced::Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))),
                    border: iced::Border { radius: 6.0.into(), ..Default::default() },
                    ..Default::default()
                });
                row![
                    alias_icon,
                    Space::new().width(10),
                    column![
                        text(alias).size(self.config.font.size),
                        text(target).size(self.config.font.description_size).style(description_text_style(&self.colors)),
                    ]
                    .spacing(2),
                ]
                .align_y(Alignment::Center)
                .into()
            }

            LaunchItem::File { path, name } => {
                let file_icon = container(
                    text("📄")
                        .size(ICON_SIZE * 0.5)
                        .style(accent_text_style(&self.colors)),
                )
                .width(ICON_SIZE)
                .height(ICON_SIZE)
                .center_x(ICON_SIZE)
                .center_y(ICON_SIZE)
                .style(|_: &Theme| container::Style {
                    background: Some(iced::Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))),
                    border: iced::Border { radius: 6.0.into(), ..Default::default() },
                    ..Default::default()
                });
                let display_path = path.display().to_string();
                let short = if display_path.len() > 45 { format!("...{}", &display_path[display_path.len()-42..]) } else { display_path };
                row![
                    file_icon,
                    Space::new().width(10),
                    column![
                        text(name).size(self.config.font.size),
                        text(short).size(self.config.font.description_size).style(description_text_style(&self.colors)),
                    ]
                    .spacing(2),
                ]
                .align_y(Alignment::Center)
                .into()
            }

            LaunchItem::Command { exec } => {
                let cmd_icon = container(
                    text(">_")
                        .size(ICON_SIZE * 0.45)
                        .style(accent_text_style(&self.colors)),
                )
                .width(ICON_SIZE)
                .height(ICON_SIZE)
                .center_x(ICON_SIZE)
                .center_y(ICON_SIZE)
                .style(|_: &Theme| container::Style {
                    background: Some(iced::Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))),
                    border: iced::Border { radius: 6.0.into(), ..Default::default() },
                    ..Default::default()
                });

                let cmd_text = text(exec).size(self.config.font.size);

                row![cmd_icon, Space::new().width(10), cmd_text]
                    .align_y(Alignment::Center)
                    .into()
            }
        };

        // Estilo del botón: seleccionado = acento, hover = sutil
        let hover_color = self.colors.item_hover;
        let sel_color = self.colors.item_selected;
        let text_color = self.colors.item_text;
        let radius = border_radius;

        button(item_content)
            .on_press(Message::Launch(index))
            .padding([6, 10])
            .width(Fill)
            .style(move |_: &Theme, status: button::Status| {
                let bg = if is_selected {
                    sel_color
                } else {
                    match status {
                        button::Status::Hovered | button::Status::Pressed => hover_color,
                        _ => Color::TRANSPARENT,
                    }
                };
                button::Style {
                    background: Some(iced::Background::Color(bg)),
                    text_color,
                    border: iced::Border {
                        color: Color::TRANSPARENT,
                        width: 0.0,
                        radius: (radius * 0.5).into(),
                    },
                    ..Default::default()
                }
            })
            .into()
    }

    /// Crea un widget de icono (SVG/PNG o placeholder con inicial).
    fn make_icon<'a>(&'a self, path: Option<&PathBuf>, fallback_name: &str) -> Element<'a, Message> {
        match path {
            Some(p) => {
                if is_svg(p) {
                    svg(svg::Handle::from_path(p))
                        .width(ICON_SIZE)
                        .height(ICON_SIZE)
                        .into()
                } else {
                    image(image::Handle::from_path(p))
                        .width(ICON_SIZE)
                        .height(ICON_SIZE)
                        .into()
                }
            }
            None => {
                let ch = fallback_name
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .to_string();

                container(
                    text(ch)
                        .size(ICON_SIZE * 0.5)
                        .style(accent_text_style(&self.colors)),
                )
                .width(ICON_SIZE)
                .height(ICON_SIZE)
                .center_x(ICON_SIZE)
                .center_y(ICON_SIZE)
                .style(|_: &Theme| container::Style {
                    background: Some(iced::Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))),
                    border: iced::Border { radius: 6.0.into(), ..Default::default() },
                    ..Default::default()
                })
                .into()
            }
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        keyboard::listen().filter_map(|event| match event {
            // Teclas que producen texto: si el input no tiene foco, las manejamos como AppendToQuery.
            // Excluimos caracteres de control (\r, \n) para no provocar cierre o comportamiento raro.
            keyboard::Event::KeyPressed { text: Some(t), .. } if !t.trim().is_empty()
                && !t.chars().any(|c| c.is_control()) =>
                Some(Message::AppendToQuery(t.to_string())),
            keyboard::Event::KeyPressed { key: keyboard::Key::Character(_), .. } => None,
            keyboard::Event::KeyPressed { key: keyboard::Key::Unidentified, .. } => None,
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape), ..
            } => Some(Message::Escape),
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::ArrowDown), modifiers, ..
            } => Some(Message::KeyPressed(
                keyboard::Key::Named(keyboard::key::Named::ArrowDown), modifiers,
            )),
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::ArrowUp), modifiers, ..
            } => Some(Message::KeyPressed(
                keyboard::Key::Named(keyboard::key::Named::ArrowUp), modifiers,
            )),
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Tab), modifiers, ..
            } => Some(Message::KeyPressed(
                keyboard::Key::Named(keyboard::key::Named::Tab), modifiers,
            )),
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Home), modifiers, ..
            } => Some(Message::KeyPressed(
                keyboard::Key::Named(keyboard::key::Named::Home), modifiers,
            )),
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::End), modifiers, ..
            } => Some(Message::KeyPressed(
                keyboard::Key::Named(keyboard::key::Named::End), modifiers,
            )),
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::PageDown), modifiers, ..
            } => Some(Message::KeyPressed(
                keyboard::Key::Named(keyboard::key::Named::PageDown), modifiers,
            )),
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::PageUp), modifiers, ..
            } => Some(Message::KeyPressed(
                keyboard::Key::Named(keyboard::key::Named::PageUp), modifiers,
            )),
            _ => None,
        })
    }

    pub fn title(&self) -> String {
        String::from(WINDOW_TITLE)
    }
}
