# Rauncher

A fast, customizable application launcher for Linux built in Rust. Inspired by macOS Spotlight.

## Features

- **Fuzzy search** with strict substring matching for accurate results
- **Application icons** resolved from system icon themes (PNG/SVG)
- **Open windows detection** via Hyprland IPC — see which apps are running and switch to their windows directly
- **Categorized results**: Apps, Windows, and direct Commands
- **Dynamic window resizing** — compact search bar that expands with results
- **Fully customizable** via `~/.config/rauncher/config.toml`:
  - Colors (background, text, accents, selection)
  - Fonts (sizes for input, results, descriptions)
  - Window (dimensions, border radius, max results)
  - Behavior (placeholder text, show descriptions, close on launch)
- **Hyprland-native** — floating, centered, pinned window with proper window rules
- **Snap & Flatpak support** — discovers apps from all standard desktop entry paths

## Dependencies

- Rust 1.70+
- A Wayland compositor (optimized for [Hyprland](https://hyprland.org/))
- System icon theme (e.g., Papirus, Adwaita)

## Build

```bash
make
# o
cargo build --release
```

El binario estará en `target/release/rauncher`. **Siempre usa release** (nunca debug).

## Usage

```bash
./target/release/rauncher
```

### Hyprland keybind (recommended)

Add to your Hyprland config:

```
bind = SUPER, SPACE, exec, /path/to/rauncher
```

### Hyprland window rules

Add to your Hyprland `WindowRules.conf`:

```
windowrule {
    name = Rauncher
    match:class = ^(rauncher)$
    float = on
    size = 680 76
    center = on
    pin = on
}
```

## Configuration

On first run, a default config is created at `~/.config/rauncher/config.toml`:

```toml
[window]
width = 680.0
height = 700.0
border_radius = 14.0

[colors]
background = "#1e1e2ef2"
item_selected = "#45475a"
accent = "#cba6f7"

[behavior]
max_results = 7
show_description = true
close_on_launch = true
placeholder = "Buscar..."
```

See the generated file for all available options.

## License

MIT
