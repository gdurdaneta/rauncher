use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

/// Ventana abierta en Hyprland.
#[derive(Debug, Clone)]
pub struct HyprWindow {
    pub title: String,
    pub class: String,
    pub address: String,
    pub icon_path: Option<PathBuf>,
}

/// Dirección de nuestra ventana en Hyprland (cacheada).
static WINDOW_ADDR: OnceLock<String> = OnceLock::new();

/// Detecta si estamos en Hyprland.
pub fn is_hyprland() -> bool {
    std::env::var("HYPRLAND_INSTANCE_SIGNATURE").is_ok()
}

/// Intenta configurar reglas de ventana en Hyprland vía hyprctl keyword.
/// Nota: En Hyprland ≥ 0.53, es preferible tener las reglas en el config
/// (~/.config/hypr/UserConfigs/WindowRules.conf) ya que `hyprctl keyword`
/// tiene limitaciones con la sintaxis.
pub fn set_hyprland_window_rules(_width: u32, _height: u32) {
    // Las reglas se configuran en el archivo de config de Hyprland.
    // Este método solo intenta como backup por si el usuario no tiene las reglas.
    let class = "rauncher";
    log::info!(
        "Hyprland: esperando reglas de config para class:{}",
        class,
    );
}

/// Busca la dirección de nuestra ventana en Hyprland por PID.
fn find_our_window_address() -> Option<String> {
    let our_pid = std::process::id() as u64;

    let output = Command::new("hyprctl")
        .args(["clients", "-j"])
        .output()
        .ok()?;

    let json_str = std::str::from_utf8(&output.stdout).ok()?;
    let clients: Vec<serde_json::Value> = serde_json::from_str(json_str).ok()?;

    for client in &clients {
        let pid = client.get("pid").and_then(|p| p.as_u64()).unwrap_or(0);
        if pid == our_pid {
            if let Some(addr) = client.get("address").and_then(|a| a.as_str()) {
                return Some(addr.to_string());
            }
        }
    }

    None
}

/// Obtiene (y cachea) la dirección de nuestra ventana.
fn get_window_address() -> Option<&'static String> {
    if let Some(addr) = WINDOW_ADDR.get() {
        return Some(addr);
    }

    if let Some(addr) = find_our_window_address() {
        let _ = WINDOW_ADDR.set(addr);
        WINDOW_ADDR.get()
    } else {
        None
    }
}

/// Ejecuta un dispatch de Hyprland sobre nuestra ventana.
fn hyprctl_dispatch(action: &str, args: &str) -> bool {
    if let Some(addr) = get_window_address() {
        let full_args = if args.is_empty() {
            format!("address:{}", addr)
        } else {
            format!("{},address:{}", args, addr)
        };

        let result = Command::new("hyprctl")
            .args(["dispatch", action, &full_args])
            .output();

        match result {
            Ok(o) => o.status.success(),
            Err(_) => false,
        }
    } else {
        false
    }
}

/// Mueve nuestra ventana al monitor donde está el cursor y la centra.
fn move_to_cursor_monitor() {
    // Obtener el monitor donde está el cursor
    if let Ok(output) = Command::new("hyprctl").args(["cursorpos", "-j"]).output() {
        if let Ok(json_str) = std::str::from_utf8(&output.stdout) {
            if let Ok(pos) = serde_json::from_str::<serde_json::Value>(json_str) {
                let _cx = pos.get("x").and_then(|v| v.as_i64()).unwrap_or(0);
                let _cy = pos.get("y").and_then(|v| v.as_i64()).unwrap_or(0);
                log::info!("Cursor en ({}, {})", _cx, _cy);
            }
        }
    }

    // Mover la ventana al monitor con el cursor usando movetoworkspace
    // Primero obtener el monitor activo (donde está el cursor)
    if let Ok(output) = Command::new("hyprctl").args(["activeworkspace", "-j"]).output() {
        if let Ok(json_str) = std::str::from_utf8(&output.stdout) {
            if let Ok(ws) = serde_json::from_str::<serde_json::Value>(json_str) {
                if let Some(monitor_name) = ws.get("monitor").and_then(|m| m.as_str()) {
                    log::info!("Monitor activo: {}", monitor_name);
                    // Mover nuestra ventana a ese monitor
                    hyprctl_dispatch("movewindow", &format!("mon:{}", monitor_name));
                    std::thread::sleep(Duration::from_millis(30));
                }
            }
        }
    }

    // Centrar en ese monitor
    hyprctl_dispatch("centerwindow", "");
}

/// Setup de fallback: busca la ventana por PID, la mueve al monitor activo
/// y la centra. También cachea la dirección de la ventana.
pub fn setup_hyprland_float_fallback(width: u32, height: u32) {
    std::thread::spawn(move || {
        for attempt in 0..15 {
            std::thread::sleep(Duration::from_millis(100));

            if find_our_window_address().is_some() {
                let _ = get_window_address();
                log::info!(
                    "Hyprland: ventana encontrada en intento {} (addr: {:?})",
                    attempt + 1,
                    WINDOW_ADDR.get()
                );

                // Las reglas de config deberían haber hecho la ventana flotante.
                if !is_our_window_floating() {
                    log::warn!("Hyprland fallback: ventana NO flotante, aplicando dispatch");
                    hyprctl_dispatch("togglefloating", "");
                    std::thread::sleep(Duration::from_millis(50));
                    hyprctl_dispatch(
                        "resizewindowpixel",
                        &format!("exact {} {}", width, height),
                    );
                    std::thread::sleep(Duration::from_millis(50));
                }

                // Siempre mover al monitor activo y centrar
                move_to_cursor_monitor();

                log::info!("Hyprland: ventana lista {}x{}", width, height);
                return;
            }
        }
        log::error!("Hyprland: no se encontró la ventana después de 15 intentos");
    });
}

/// Verifica si nuestra ventana ya es flotante.
fn is_our_window_floating() -> bool {
    let our_pid = std::process::id() as u64;

    let output = match Command::new("hyprctl").args(["clients", "-j"]).output() {
        Ok(o) => o,
        Err(_) => return false,
    };

    let json_str = match std::str::from_utf8(&output.stdout) {
        Ok(s) => s,
        Err(_) => return false,
    };

    if let Ok(clients) = serde_json::from_str::<Vec<serde_json::Value>>(json_str) {
        for client in &clients {
            let pid = client.get("pid").and_then(|p| p.as_u64()).unwrap_or(0);
            if pid == our_pid {
                return client
                    .get("floating")
                    .and_then(|f| f.as_bool())
                    .unwrap_or(false);
            }
        }
    }

    false
}

/// Redimensiona y re-centra la ventana en Hyprland.
pub fn resize_hyprland(width: u32, height: u32) {
    hyprctl_dispatch(
        "resizewindowpixel",
        &format!("exact {} {}", width, height),
    );
    // Re-centrar después de redimensionar
    hyprctl_dispatch("centerwindow", "");
}

/// Minimiza nuestra ventana del launcher en Hyprland.
pub fn minimize_our_window() {
    if let Some(addr) = get_window_address() {
        let _ = Command::new("hyprctl")
            .args(["dispatch", "movetoworkspacesilent", &format!("special:hidden,address:{}", addr)])
            .output();
        log::debug!("Hyprland: launcher movido a workspace oculto");
    }
}

/// Enfoca una ventana existente en Hyprland por clase.
/// Devuelve true si se encontró y enfocó la ventana.
pub fn focus_window_by_class(class: &str) -> bool {
    let result = Command::new("hyprctl")
        .args(["dispatch", "focuswindow", &format!("class:{}", class)])
        .output();

    match result {
        Ok(o) => {
            let out = String::from_utf8_lossy(&o.stdout);
            let success = out.trim() == "ok";
            if success {
                log::info!("Hyprland: enfocada ventana class:{}", class);
            } else {
                log::debug!("Hyprland: focuswindow class:{} -> {}", class, out.trim());
            }
            success
        }
        Err(_) => false,
    }
}

/// Intenta enfocar una ventana existente de una app.
/// Busca por address en las ventanas de Hyprland (más fiable), luego fallback por clase.
/// Devuelve true si logró enfocar alguna ventana.
pub fn try_focus_existing_window(
    exec: &str,
    name: &str,
    wm_class: Option<&str>,
) -> bool {
    let exec_name = exec
        .split_whitespace()
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_lowercase();

    log::info!(
        "try_focus: exec_name='{}' name='{}' wm_class={:?}",
        exec_name, name, wm_class
    );

    // Buscar la ventana por address en Hyprland (más fiable que por clase)
    let our_pid = std::process::id() as u64;
    if let Ok(output) = Command::new("hyprctl").args(["clients", "-j"]).output() {
        if let Ok(json_str) = std::str::from_utf8(&output.stdout) {
            if let Ok(clients) = serde_json::from_str::<Vec<serde_json::Value>>(json_str) {
                for client in &clients {
                    let pid = client.get("pid").and_then(|p| p.as_u64()).unwrap_or(0);
                    if pid == our_pid {
                        continue;
                    }
                    let client_class = client
                        .get("class")
                        .and_then(|c| c.as_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let client_addr = client
                        .get("address")
                        .and_then(|a| a.as_str())
                        .unwrap_or("");

                    if client_class.is_empty() || client_addr.is_empty() {
                        continue;
                    }

                    let matches = if let Some(wm) = wm_class {
                        client_class == wm.to_lowercase()
                    } else {
                        false
                    } || (!exec_name.is_empty() && client_class == exec_name)
                      || client_class == name.to_lowercase();

                    if matches {
                        log::info!(
                            "try_focus: MATCH encontrado addr={} class='{}'",
                            client_addr, client_class
                        );
                        return focus_window_by_address(client_addr);
                    }
                }
                log::info!("try_focus: no se encontró match por address entre {} clientes", clients.len());
            }
        }
    }

    // Fallback: intentar por clase directamente
    log::info!("try_focus: fallback por clase");

    if let Some(wm) = wm_class {
        if focus_window_by_class(wm) { return true; }
        if focus_window_by_class(&wm.to_lowercase()) { return true; }
    }

    if !exec_name.is_empty() && focus_window_by_class(&exec_name) {
        return true;
    }

    if focus_window_by_class(name) { return true; }
    if focus_window_by_class(&name.to_lowercase()) { return true; }

    log::warn!("try_focus: NO se pudo enfocar ninguna ventana");
    false
}

/// Enfoca una ventana específica por su dirección en Hyprland.
pub fn focus_window_by_address(address: &str) -> bool {
    let result = Command::new("hyprctl")
        .args(["dispatch", "focuswindow", &format!("address:{}", address)])
        .output();

    match result {
        Ok(o) => {
            let out = String::from_utf8_lossy(&o.stdout);
            let success = out.trim() == "ok";
            if success {
                log::info!("Hyprland: enfocada ventana address:{}", address);
            } else {
                log::warn!("Hyprland: focuswindow address:{} -> {}", address, out.trim());
            }
            success
        }
        Err(_) => false,
    }
}

/// Obtiene la lista de ventanas abiertas en Hyprland con sus títulos.
/// Excluye nuestra propia ventana.
pub fn get_hyprland_windows() -> Vec<HyprWindow> {
    let our_pid = std::process::id() as u64;

    let output = match Command::new("hyprctl").args(["clients", "-j"]).output() {
        Ok(o) => o,
        Err(_) => return Vec::new(),
    };

    let json_str = match std::str::from_utf8(&output.stdout) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };

    let clients: Vec<serde_json::Value> = match serde_json::from_str(json_str) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };

    let mut windows = Vec::new();
    for client in &clients {
        let pid = client.get("pid").and_then(|p| p.as_u64()).unwrap_or(0);
        if pid == our_pid {
            continue; // Excluir nuestra ventana
        }

        let title = client
            .get("title")
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .to_string();
        let class = client
            .get("class")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .to_string();
        let address = client
            .get("address")
            .and_then(|a| a.as_str())
            .unwrap_or("")
            .to_string();

        if title.is_empty() && class.is_empty() {
            continue;
        }

        // Intentar resolver icono por class name
        let icon_path = if !class.is_empty() {
            crate::icon::resolve_icon(&class)
                .or_else(|| crate::icon::resolve_icon(&class.to_lowercase()))
        } else {
            None
        };

        windows.push(HyprWindow {
            title,
            class,
            address,
            icon_path,
        });
    }

    windows
}

// ─── Detección de apps en ejecución ─────────────────────────────────────────

/// Obtiene las clases de todas las ventanas abiertas en Hyprland.
pub fn get_hyprland_window_classes() -> HashSet<String> {
    let mut classes = HashSet::new();

    let output = match Command::new("hyprctl").args(["clients", "-j"]).output() {
        Ok(o) => o,
        Err(_) => return classes,
    };

    let json_str = match std::str::from_utf8(&output.stdout) {
        Ok(s) => s,
        Err(_) => return classes,
    };

    if let Ok(clients) = serde_json::from_str::<Vec<serde_json::Value>>(json_str) {
        for client in &clients {
            if let Some(class) = client.get("class").and_then(|c| c.as_str()) {
                if !class.is_empty() {
                    classes.insert(class.to_lowercase());
                }
            }
            if let Some(class) = client.get("initialClass").and_then(|c| c.as_str()) {
                if !class.is_empty() {
                    classes.insert(class.to_lowercase());
                }
            }
            // También guardar initialTitle para matching por título
            if let Some(title) = client.get("initialTitle").and_then(|t| t.as_str()) {
                if !title.is_empty() {
                    classes.insert(title.to_lowercase());
                }
            }
        }
    }

    classes
}

/// Obtiene procesos en ejecución leyendo /proc.
pub fn get_running_processes() -> HashSet<String> {
    let mut procs = HashSet::new();

    let proc_dir = match std::fs::read_dir("/proc") {
        Ok(d) => d,
        Err(_) => return procs,
    };

    for entry in proc_dir.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();

        if !name_str.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }

        let comm_path = entry.path().join("comm");
        if let Ok(comm) = std::fs::read_to_string(&comm_path) {
            let proc_name = comm.trim().to_lowercase();
            if !proc_name.is_empty() {
                procs.insert(proc_name);
            }
        }
    }

    procs
}

/// Obtiene la lista combinada de apps en ejecución.
pub fn get_running_apps() -> HashSet<String> {
    let mut running = HashSet::new();

    if is_hyprland() {
        running.extend(get_hyprland_window_classes());
    }

    running.extend(get_running_processes());
    running
}

/// Verifica si una app está en ejecución.
pub fn is_app_running(
    exec: &str,
    name: &str,
    wm_class: Option<&str>,
    running: &HashSet<String>,
) -> bool {
    let exec_name = exec
        .split_whitespace()
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_lowercase();

    if !exec_name.is_empty() && running.contains(&exec_name) {
        return true;
    }

    if let Some(wm) = wm_class {
        if running.contains(&wm.to_lowercase()) {
            return true;
        }
    }

    if running.contains(&name.to_lowercase()) {
        return true;
    }

    false
}
