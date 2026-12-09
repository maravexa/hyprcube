use hyprcube_core::color::Color;
use hyprcube_core::layout::Rect;
use hyprcube_core::render::fill_rounded_rect;
use hyprcube_core::widget::{Constraints, Event, EventResponse, Size};
use std::cell::Cell;
use std::path::{Path, PathBuf};

use crate::{form, PanelError, PanelField, SettingsPanel};

// ── Layout constants ─────────────────────────────────────────────────────────

const H_PAD: f32 = 24.0;
const V_PAD: f32 = 24.0;
// ── AppStatus ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub enum AppStatus {
    Installed,
    NotFound,
}

impl AppStatus {
    fn as_str(&self) -> &'static str {
        match self {
            AppStatus::Installed => "installed",
            AppStatus::NotFound => "not found",
        }
    }
}

// ── Sync IPC helpers (no external processes) ──────────────────────────────────

fn ipc_socket_path() -> Option<std::path::PathBuf> {
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR").ok()?;
    let instance_sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    let path = std::path::PathBuf::from(runtime_dir)
        .join("hypr")
        .join(&instance_sig)
        .join(".socket.sock");
    if path.exists() {
        Some(path)
    } else {
        None
    }
}

fn ipc_request_sync(socket_path: &std::path::Path, command: &str) -> Option<String> {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;

    let mut stream = UnixStream::connect(socket_path).ok()?;
    stream.write_all(command.as_bytes()).ok()?;
    stream.shutdown(std::net::Shutdown::Write).ok()?;
    let mut buf = String::new();
    stream.read_to_string(&mut buf).ok()?;
    Some(buf)
}

fn ipc_query_json(command: &str) -> Option<serde_json::Value> {
    let path = ipc_socket_path()?;
    let raw = ipc_request_sync(&path, &format!("j/{command}"))?;
    serde_json::from_str(&raw).ok()
}

// ── SystemInfo ────────────────────────────────────────────────────────────────

/// Snapshot of system information collected once at panel creation (or refresh).
pub struct SystemInfo {
    pub hyprcube_version: String,
    pub hyprland_version: Option<String>,
    pub kernel: String,
    pub hostname: String,
    pub uptime: String,
    pub cpu: String,
    pub memory_used: String,
    pub memory_total: String,
    pub adapters: Vec<Adapter>,
    pub os: String,
    pub session_type: String,
}

impl SystemInfo {
    /// Collect all system information (best-effort; graceful fallbacks).
    pub fn collect() -> Self {
        let (memory_used, memory_total) = memory_info();
        Self {
            hyprcube_version: env!("CARGO_PKG_VERSION").to_string(),
            hyprland_version: hyprland_version(),
            kernel: kernel_version(),
            hostname: hostname(),
            uptime: uptime(),
            cpu: cpu_model(),
            memory_used,
            memory_total,
            adapters: adapters(),
            os: os_field("PRETTY_NAME").unwrap_or_else(|| "Linux".into()),
            session_type: session_type(),
        }
    }
}

// ── System-info helpers (no Command::new) ─────────────────────────────────────

fn hyprland_version() -> Option<String> {
    let json = ipc_query_json("version")?;
    // Hyprland returns { "tag": "v0.42.0", ... }
    let tag = json["tag"].as_str()?;
    Some(tag.trim_start_matches('v').to_string())
}

fn kernel_version() -> String {
    // /proc/version: "Linux version 6.8.0-arch1 (builder@…) …"
    if let Ok(content) = std::fs::read_to_string("/proc/version") {
        if let Some(v) = content.split_whitespace().nth(2) {
            return v.to_string();
        }
    }
    "unknown".to_string()
}

fn hostname() -> String {
    if let Ok(h) = std::fs::read_to_string("/etc/hostname") {
        let h = h.trim().to_string();
        if !h.is_empty() {
            return h;
        }
    }
    "unknown".to_string()
}

fn uptime() -> String {
    // /proc/uptime: "<total_seconds> <idle_seconds>"
    if let Ok(content) = std::fs::read_to_string("/proc/uptime") {
        if let Some(s) = content.split_whitespace().next() {
            if let Ok(secs) = s.parse::<f64>() {
                return format_uptime(secs);
            }
        }
    }
    "unknown".to_string()
}

/// Format a seconds value as "Xd Xh Xm" (or "Xh Xm" when < 1 day).
fn format_uptime(secs: f64) -> String {
    let total = secs as u64;
    let days = total / 86_400;
    let hours = (total % 86_400) / 3_600;
    let mins = (total % 3_600) / 60;
    if days > 0 {
        format!("{}d {}h {}m", days, hours, mins)
    } else {
        format!("{}h {}m", hours, mins)
    }
}

fn cpu_model() -> String {
    if let Ok(content) = std::fs::read_to_string("/proc/cpuinfo") {
        for line in content.lines() {
            if line.starts_with("model name") {
                if let Some((_, name)) = line.split_once(':') {
                    return name.trim().to_string();
                }
            }
        }
    }
    "unknown".to_string()
}

/// Returns (used_gb, total_gb) formatted strings.
fn memory_info() -> (String, String) {
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;

    if let Ok(content) = std::fs::read_to_string("/proc/meminfo") {
        for line in content.lines() {
            if line.starts_with("MemTotal:") {
                if let Some(n) = line.split_whitespace().nth(1) {
                    total_kb = n.parse().unwrap_or(0);
                }
            } else if line.starts_with("MemAvailable:") {
                if let Some(n) = line.split_whitespace().nth(1) {
                    avail_kb = n.parse().unwrap_or(0);
                }
            }
        }
        if total_kb > 0 {
            let used_gb = (total_kb.saturating_sub(avail_kb)) as f64 / 1_048_576.0;
            let total_gb = total_kb as f64 / 1_048_576.0;
            return (
                format!("{:.1} GiB", used_gb),
                format!("{:.1} GiB", total_gb),
            );
        }
    }
    ("unknown".to_string(), "unknown".to_string())
}

#[derive(Debug)]
pub struct Adapter {
    pub model: String,
    pub driver: Option<String>,
    pub vram: Option<u64>,
}

fn read_trim(path: impl AsRef<Path>) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let value = text.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn amd_model(database: &str, device: &str, revision: &str) -> Option<String> {
    database.lines().find_map(|line| {
        let mut fields = line.splitn(3, ',').map(str::trim);
        let id = fields.next()?;
        let rev = fields.next()?;
        let name = fields.next()?;
        (id.eq_ignore_ascii_case(device) && rev.eq_ignore_ascii_case(revision)).then(|| name.into())
    })
}

fn pci_model(database: &str, vendor: &str, device: &str) -> Option<String> {
    let mut in_vendor = false;
    for line in database.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !line.starts_with('\t') {
            in_vendor = line.split_whitespace().next() == Some(vendor);
        } else if in_vendor && !line.starts_with("\t\t") {
            let (id, name) = line.trim().split_once(char::is_whitespace)?;
            if id == device {
                return Some(name.trim().into());
            }
        }
    }
    None
}

fn adapters() -> Vec<Adapter> {
    let mut cards = std::fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_name().to_str().is_some_and(|name| {
                name.strip_prefix("card")
                    .is_some_and(|n| n.parse::<u32>().is_ok())
            })
        })
        .map(|e| e.path().join("device"))
        .collect::<Vec<_>>();
    cards.sort();
    let amd = std::fs::read_to_string("/usr/share/libdrm/amdgpu.ids").unwrap_or_default();
    let pci = std::fs::read_to_string("/usr/share/hwdata/pci.ids")
        .or_else(|_| std::fs::read_to_string("/usr/share/misc/pci.ids"))
        .unwrap_or_default();
    cards
        .into_iter()
        .filter(|p| p.exists())
        .map(|p| {
            let id = |key| {
                read_trim(p.join(key))
                    .unwrap_or_default()
                    .trim_start_matches("0x")
                    .to_owned()
            };
            let vendor = id("vendor");
            let device = id("device");
            let model = read_trim(p.join("product_name"))
                .or_else(|| {
                    (vendor == "1002")
                        .then(|| amd_model(&amd, &device, &id("revision")))
                        .flatten()
                })
                .or_else(|| pci_model(&pci, &vendor, &device))
                .unwrap_or_else(|| {
                    if vendor.is_empty() || device.is_empty() {
                        "Unknown adapter".into()
                    } else {
                        format!("PCI {vendor}:{device}")
                    }
                });
            let driver = std::fs::read_link(p.join("driver"))
                .ok()
                .and_then(|p| p.file_name()?.to_str().map(str::to_owned));
            let vram = read_trim(p.join("mem_info_vram_total"))
                .and_then(|s| s.parse().ok())
                .filter(|n| *n > 0);
            Adapter {
                model,
                driver,
                vram,
            }
        })
        .collect()
}

fn os_field(key: &str) -> Option<String> {
    let data = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .ok()?;
    data.lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.trim_matches(['"', '\'']).to_owned())
}

const LOGO_SIZE: u32 = 156;
const GENERIC_LOGO: &str = include_str!("../assets/system.svg");

fn distro_logo(hint: Option<String>, id: Option<String>) -> tiny_skia::Pixmap {
    let candidates = hint
        .into_iter()
        .chain(id.into_iter().flat_map(|id| [format!("{id}-logo"), id]));
    let options = resvg::usvg::Options::default();
    let roots = [
        "/usr/share/pixmaps",
        "/usr/share/icons/hicolor/scalable/apps",
        "/usr/share/icons/hicolor/scalable/places",
        "/usr/share/icons/breeze/places/64",
    ];
    let tree = candidates
        .filter(|name| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        .find_map(|name| {
            roots.iter().find_map(|dir| {
                let bytes = std::fs::read(PathBuf::from(dir).join(format!("{name}.svg"))).ok()?;
                resvg::usvg::Tree::from_data(&bytes, &options).ok()
            })
        })
        .unwrap_or_else(|| {
            resvg::usvg::Tree::from_str(GENERIC_LOGO, &options).expect("embedded system icon")
        });
    let mut image = tiny_skia::Pixmap::new(LOGO_SIZE, LOGO_SIZE).unwrap();
    let scale = LOGO_SIZE as f32 / tree.size().width().max(tree.size().height());
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut image.as_mut(),
    );
    image
}

fn session_type() -> String {
    if let Ok(t) = std::env::var("XDG_SESSION_TYPE") {
        if !t.is_empty() {
            return t;
        }
    }
    if std::env::var("WAYLAND_DISPLAY").is_ok() {
        return "Wayland".to_string();
    }
    "unknown".to_string()
}

/// Check for an executable on the session PATH.
fn ecosystem_status(command: &str) -> AppStatus {
    use std::os::unix::fs::PermissionsExt;
    let installed = std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|d| {
            std::fs::metadata(d.join(command))
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
    });
    if installed {
        AppStatus::Installed
    } else {
        AppStatus::NotFound
    }
}

fn parse_hex(hex: &str) -> Color {
    Color::from_hex(hex).unwrap_or(Color::new(0.5, 0.5, 0.5, 1.0))
}

// ── AboutPanel ────────────────────────────────────────────────────────────────

pub struct AboutPanel {
    info: SystemInfo,
    logo: tiny_skia::Pixmap,
    scroll: Cell<f32>,
    max_scroll: Cell<f32>,
    pointer: Option<(f32, f32)>,
    hyprdeck_status: AppStatus,
    hyprsaver_status: AppStatus,
    /// Screen-space bounds of the "↻ Refresh" button (updated each paint).
    refresh_btn: std::cell::Cell<Rect>,
}

impl AboutPanel {
    pub fn new() -> Self {
        Self {
            info: SystemInfo::collect(),
            logo: distro_logo(os_field("LOGO"), os_field("ID")),
            scroll: Cell::new(0.),
            max_scroll: Cell::new(0.),
            pointer: None,
            hyprdeck_status: ecosystem_status("hyprdeck"),
            hyprsaver_status: ecosystem_status("hyprsaver"),
            refresh_btn: std::cell::Cell::new(Rect::default()),
        }
    }

    /// Re-collect all system info (e.g. uptime, memory).
    fn refresh(&mut self) {
        self.info = SystemInfo::collect();
        self.hyprdeck_status = ecosystem_status("hyprdeck");
        self.hyprsaver_status = ecosystem_status("hyprsaver");
    }

    /// Access the collected system info.
    pub fn system_info(&self) -> &SystemInfo {
        &self.info
    }
}

impl Default for AboutPanel {
    fn default() -> Self {
        Self::new()
    }
}

// ── SettingsPanel impl ────────────────────────────────────────────────────────

impl SettingsPanel for AboutPanel {
    fn title(&self) -> &str {
        "About"
    }
    fn icon(&self) -> &str {
        "help-about"
    }

    fn uses_custom_layout(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<PanelField> {
        Vec::new()
    }

    fn set_value(&mut self, key: &str, _value: &str) -> Result<String, PanelError> {
        Err(PanelError::UnknownKey(key.to_string()))
    }

    fn build_form(&self, content_width: f32) -> form::FormLayout {
        form::FormLayout::from_fields(Vec::new(), content_width)
    }

    fn measure(&self, constraints: Constraints) -> Size {
        Size {
            width: constraints.max_width,
            height: constraints.max_height,
        }
    }

    fn paint(
        &self,
        bounds: Rect,
        pixmap: &mut tiny_skia::PixmapMut<'_>,
        ctx: &mut hyprcube_core::text::RenderContext<'_>,
    ) {
        let overlay = parse_hex(&ctx.palette.colors.overlay);
        let accent = parse_hex(&ctx.palette.colors.accent);
        let fg = parse_hex(&ctx.palette.colors.foreground);
        let font_size = ctx.palette.fonts.size as f32;
        let x = bounds.x + H_PAD;
        let w = (bounds.width - 2. * H_PAD).max(1.);
        let origin = bounds.y + V_PAD - self.scroll.get();
        let mut y = origin;
        let row = (font_size * 1.55).max(22.);
        let visible = |y: f32| y >= bounds.y && y + row <= bounds.y + bounds.height;
        if visible(y) {
            ctx.text.draw_text(
                pixmap,
                &format!("HyprCube  v{}", self.info.hyprcube_version),
                x,
                y,
                font_size + 5.,
                fg,
                w - 90.,
            );
        }
        let refresh = Rect {
            x: x + w - 76.,
            y,
            width: 76.,
            height: row,
        };
        self.refresh_btn
            .set(if visible(y) { refresh } else { Rect::default() });
        if visible(y) {
            ctx.text
                .draw_text(pixmap, "Refresh", refresh.x, y, font_size, accent, 76.);
        }
        y += row + 14.;
        let logo_size = (w * 0.25).clamp(48., LOGO_SIZE as f32);
        if visible(y) && y + logo_size <= bounds.y + bounds.height {
            let scale = logo_size / LOGO_SIZE as f32;
            pixmap.draw_pixmap(
                0,
                0,
                self.logo.as_ref(),
                &Default::default(),
                tiny_skia::Transform::from_scale(scale, scale).post_translate(x, y),
                None,
            );
        }
        let facts_x = x + logo_size + 18.;
        let bright = parse_hex(
            ctx.palette
                .colors
                .emphasis
                .as_ref()
                .unwrap_or(&ctx.palette.colors.accent),
        );
        let highlight = |pixmap: &mut tiny_skia::PixmapMut<'_>,
                         left: f32,
                         top: f32,
                         height: f32| {
            let rect = Rect {
                x: left - 4.,
                y: top,
                width: x + w - left + 8.,
                height,
            };
            if self
                .pointer
                .is_some_and(|(px, py)| bounds.contains(px, py) && rect.contains(px, py))
            {
                let top = top.max(bounds.y);
                let bottom = (rect.y + height).min(bounds.y + bounds.height);
                if bottom > top {
                    fill_rounded_rect(pixmap, rect.x, top, rect.width, bottom - top, 4., bright);
                }
                Some(bright.contrasting_ink())
            } else {
                None
            }
        };
        let label_w = (w * 0.18).clamp(66., 110.);
        let mut facts = vec![
            ("Host", self.info.hostname.clone()),
            ("OS", self.info.os.clone()),
            ("Kernel", self.info.kernel.clone()),
            (
                "Hyprland",
                self.info
                    .hyprland_version
                    .clone()
                    .unwrap_or_else(|| "Disconnected".into()),
            ),
            ("Session", self.info.session_type.clone()),
            ("Uptime", self.info.uptime.clone()),
            ("CPU", self.info.cpu.clone()),
            (
                "Memory",
                format!("{} / {}", self.info.memory_used, self.info.memory_total),
            ),
        ];
        for adapter in &self.info.adapters {
            facts.push(("GPU", adapter.model.clone()));
            if let Some(driver) = &adapter.driver {
                facts.push(("Driver", driver.clone()));
            }
            if let Some(bytes) = adapter.vram {
                facts.push(("VRAM", format!("{:.1} GiB", bytes as f64 / 1073741824.)));
            }
        }
        for (label, value) in facts {
            let width = (x + w - facts_x - label_w).max(1.);
            let mut lines = vec![String::new()];
            for word in value.split_whitespace() {
                let line = lines.last_mut().unwrap();
                let next = if line.is_empty() {
                    word.into()
                } else {
                    format!("{line} {word}")
                };
                if !line.is_empty() && ctx.text.measure_text(&next, font_size, 10000.).0 > width {
                    lines.push(word.to_owned());
                } else {
                    *line = next;
                }
            }
            let ink = highlight(pixmap, facts_x, y, row * lines.len() as f32);
            if visible(y) {
                ctx.text.draw_text(
                    pixmap,
                    label,
                    facts_x,
                    y,
                    font_size,
                    ink.unwrap_or(accent),
                    label_w,
                );
            }
            for line in lines {
                if visible(y) {
                    ctx.text.draw_text(
                        pixmap,
                        &line,
                        facts_x + label_w,
                        y,
                        font_size,
                        ink.unwrap_or(fg),
                        width,
                    );
                }
                y += row;
            }
        }
        let section = |title: &str,
                       y: &mut f32,
                       ctx: &mut hyprcube_core::text::RenderContext<'_>,
                       pixmap: &mut tiny_skia::PixmapMut<'_>| {
            *y += 9.;
            if visible(*y) {
                let fg = highlight(pixmap, x, *y, row + 8.).unwrap_or(fg);
                fill_rounded_rect(pixmap, x, *y, w, 1., 0., overlay);
                ctx.text
                    .draw_text(pixmap, title, x, *y + 5., font_size + 2., fg, w);
            }
            *y += row + 10.;
        };
        section("Ecosystem", &mut y, ctx, pixmap);
        let col = x + (w * 0.38).min(210.);
        for (name, status) in [
            ("HyprDeck", &self.hyprdeck_status),
            ("HyprSaver", &self.hyprsaver_status),
        ] {
            if visible(y) {
                let hovered_ink = highlight(pixmap, x, y, row);
                let fg = hovered_ink.unwrap_or(fg);
                ctx.text
                    .draw_text(pixmap, name, x, y, font_size, fg, col - x);
                if *status == AppStatus::Installed {
                    let bg = parse_hex(&ctx.palette.colors.background);
                    let cyan = if bg.r + bg.g + bg.b > 1.5 {
                        Color::new(0., 0.38, 0.43, 1.)
                    } else {
                        Color::new(0.2, 0.9, 0.94, 1.)
                    };
                    ctx.text.draw_text(
                        pixmap,
                        "✓",
                        col,
                        y,
                        font_size,
                        hovered_ink.unwrap_or(cyan),
                        22.,
                    );
                }
                ctx.text.draw_text(
                    pixmap,
                    status.as_str(),
                    col + 23.,
                    y,
                    font_size,
                    fg,
                    w - (col - x) - 23.,
                );
            }
            y += row;
        }
        section("Project & licenses", &mut y, ctx, pixmap);
        for (name, license) in [
            ("HyprCube", "MIT · Mara Vexa"),
            ("HyprDeck", "MIT · Mara Vexa"),
            ("HyprSaver", "MIT · Mara Vexa"),
            ("Hyprland", "BSD-3-Clause"),
            ("Hyprpaper", "BSD-3-Clause"),
            ("Rust", "MIT or Apache-2.0"),
            ("Smithay Client Toolkit", "MIT"),
            ("tiny-skia", "BSD-3-Clause"),
            ("cosmic-text", "MIT or Apache-2.0"),
            ("resvg", "Apache-2.0 or MIT"),
        ] {
            if visible(y) {
                let hovered_ink = highlight(pixmap, x, y, row);
                let fg = hovered_ink.unwrap_or(fg);
                ctx.text
                    .draw_text(pixmap, name, x, y, font_size, fg, col - x - 4.);
                ctx.text
                    .draw_text(pixmap, license, col, y, font_size, fg, w - (col - x));
            }
            y += row;
        }
        for note in [
            "github.com/maravexa/hyprcube",
            "Full license texts accompany each source package.",
            "Distribution artwork comes from the installed OS.",
        ] {
            if visible(y) {
                let hovered_ink = highlight(pixmap, x, y, row);
                let fg = hovered_ink.unwrap_or(fg);
                ctx.text.draw_text(pixmap, note, x, y, font_size, fg, w);
            }
            y += row;
        }
        let max = (y - origin + 2. * V_PAD - bounds.height).max(0.);
        self.max_scroll.set(max);
        self.scroll.set(self.scroll.get().min(max));
        if max > 0. {
            let track = bounds.height;
            let h = track * track / (track + max);
            fill_rounded_rect(
                pixmap,
                bounds.x + bounds.width - 4.,
                bounds.y + (track - h) * self.scroll.get() / max,
                3.,
                h,
                1.5,
                overlay,
            );
        }
    }

    fn event(&mut self, event: &Event, bounds: Rect) -> EventResponse {
        if let Event::PointerMove { x, y } = *event {
            let pointer = bounds.contains(x, y).then_some((x, y));
            let changed = self.pointer != pointer;
            self.pointer = pointer;
            return EventResponse {
                consumed: changed,
                action: None,
            };
        }
        let delta = match event {
            Event::Scroll { dy, .. } => Some(dy * 30.),
            Event::KeyPress { key, .. } => match key.as_str() {
                "Down" => Some(24.),
                "Up" => Some(-24.),
                "PageDown" => Some(bounds.height * 0.8),
                "PageUp" => Some(-bounds.height * 0.8),
                "Home" => Some(-self.max_scroll.get()),
                "End" => Some(self.max_scroll.get()),
                "Return" => {
                    self.refresh();
                    Some(0.)
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(delta) = delta {
            self.scroll
                .set((self.scroll.get() + delta).clamp(0., self.max_scroll.get()));
            return EventResponse {
                consumed: true,
                action: None,
            };
        }
        if let Event::PointerUp { x, y } = event {
            if self.refresh_btn.get().contains(*x, *y) {
                self.refresh();
                return EventResponse {
                    consumed: true,
                    action: None,
                };
            }
        }
        EventResponse::ignored()
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_distribution_gets_a_visible_fallback() {
        let fallback = distro_logo(None, None);
        assert!(fallback.data().chunks_exact(4).any(|px| px[3] > 0));
        assert_eq!(
            distro_logo(
                Some("../anything".into()),
                Some("unregistered-qa-os".into())
            )
            .data(),
            fallback.data()
        );
    }

    #[test]
    fn gpu_names_use_both_ids() {
        assert_eq!(
            amd_model("73DF, C3, Mobile\n73DF, C5, Desktop", "73df", "c5").as_deref(),
            Some("Desktop")
        );
        assert!(amd_model("73DF, C3, Mobile", "73df", "c5").is_none());
        assert_eq!(
            pci_model(
                "1234  A\n\t0001  First\n1002  B\n\t0001  Second",
                "1002",
                "0001"
            )
            .as_deref(),
            Some("Second")
        );
    }
    #[test]
    fn system_info_has_version() {
        let info = SystemInfo::collect();
        assert_eq!(info.hyprcube_version, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn fields_empty_for_custom_panel() {
        let panel = AboutPanel::new();
        assert!(panel.fields().is_empty());
    }

    #[test]
    fn set_value_always_errors() {
        let mut panel = AboutPanel::new();
        assert!(panel.set_value("anything", "val").is_err());
    }

    #[test]
    fn format_uptime_with_days() {
        let s = format_uptime(93_780.0);
        assert!(s.contains('d'), "expected days in '{s}'");
        assert!(s.contains('h'), "expected hours in '{s}'");
    }

    #[test]
    fn format_uptime_hours_only() {
        let s = format_uptime(7_500.0);
        assert!(!s.contains('d'), "unexpected days in '{s}'");
        assert!(s.contains('h'), "expected hours in '{s}'");
    }

    #[test]
    fn memory_info_format() {
        let (used, total) = memory_info();
        assert!(
            used.contains("GiB") || used == "unknown",
            "unexpected: '{used}'"
        );
        assert!(
            total.contains("GiB") || total == "unknown",
            "unexpected: '{total}'"
        );
    }

    #[test]
    fn kernel_version_not_empty() {
        let k = kernel_version();
        assert!(!k.is_empty());
    }

    #[test]
    fn app_status_strings() {
        assert_eq!(AppStatus::Installed.as_str(), "installed");
        assert_eq!(AppStatus::NotFound.as_str(), "not found");
    }
}
