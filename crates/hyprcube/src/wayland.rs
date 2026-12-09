use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_dispatch2, delegate_registry,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
        Capability, SeatHandler, SeatState,
    },
    shell::{
        xdg::{
            window::{Window, WindowConfigure, WindowDecorations, WindowHandler},
            XdgShell,
        },
        WaylandSurface,
    },
    shm::{
        slot::{Buffer, SlotPool},
        Shm, ShmHandler,
    },
};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
    Connection, QueueHandle,
};

use tiny_skia::Pixmap;

use crate::config::AppConfig;
use crate::preview::PreviewEngine;
use crate::registry::PanelRegistry;
use crate::sidebar;
use hyprcube_core::color::Color;
use hyprcube_core::layout::Rect;
use hyprcube_core::palette::Palette;
use hyprcube_core::render::fill_rounded_rect;
use hyprcube_core::text::{RenderContext, TextRenderer};
use hyprcube_core::widget::Event as WidgetEvent;
use hyprcube_core::widget::WidgetAction;
use hyprcube_panels::form::FormLayout;

const ACTION_BAR_H: f32 = 48.0;
const BTN_W: f32 = 80.0;
const BTN_H: f32 = 32.0;
const BTN_GAP: f32 = 8.0;
const ERROR_BANNER_H: f32 = 32.0;

#[derive(Debug, thiserror::Error)]
pub enum WaylandError {
    #[error("HyprCube requires a Wayland compositor")]
    NoWayland,
    #[error("wayland initialization failed: {0}")]
    Init(String),
    #[error("wayland dispatch error: {0}")]
    Dispatch(String),
}

pub struct HyprCubeApp {
    // SCTK state
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    _compositor_state: CompositorState,
    _xdg_shell: XdgShell,
    shm: Shm,

    // Window
    window: Window,
    pool: SlotPool,
    buffer: Option<Buffer>,

    // App state
    registry: PanelRegistry,
    preview: PreviewEngine,
    config: AppConfig,
    /// Cached palette for rendering — synced from SharedConfigs after save/revert.
    palette: Palette,

    // Text rendering
    text_renderer: TextRenderer,

    // Window dimensions
    width: u32,
    height: u32,
    ctrl_down: bool,
    needs_redraw: bool,
    first_configure: bool,
    exit: bool,

    // Form layout (rebuilt when the active panel or window width changes)
    form: Option<FormLayout>,
    form_panel_idx: usize,
    form_content_width: f32,

    // Pointer state
    pointer: Option<wl_pointer::WlPointer>,
    pointer_x: f64,
    pointer_y: f64,
    hover_panel: Option<usize>,

    // Keyboard state
    keyboard: Option<wl_keyboard::WlKeyboard>,

    // Action bar state
    /// When Some, display the save result until the instant has elapsed.
    save_feedback: Option<(std::time::Instant, String)>,
    /// Non-empty when Hyprland reported config errors after the last save.
    config_errors: Option<String>,
}

/// Map a raw XKB keysym value to a key name string matching what `Widget::event` expects.
fn keysym_name(raw: u32) -> String {
    match raw {
        0xff08 => "BackSpace".into(),
        0xffff => "Delete".into(),
        0xff51 => "Left".into(),
        0xff52 => "Up".into(),
        0xff53 => "Right".into(),
        0xff54 => "Down".into(),
        0xff50 => "Home".into(),
        0xff57 => "End".into(),
        0xff0d | 0xff8d => "Return".into(),
        0xff1b => "Escape".into(),
        0xfe20 => "BackTab".into(),
        0x20 => "Space".into(),
        0xff55 => "PageUp".into(),
        0xff56 => "PageDown".into(),
        0xff09 => "Tab".into(),
        other => format!("{other:#010x}"),
    }
}

impl HyprCubeApp {
    fn is_dirty(&self) -> bool {
        self.preview.is_dirty() || self.registry.has_unsaved_changes()
    }

    fn apply_value_change(&mut self, key: String, value: String, section: Option<String>) {
        let rebuild_dependent_form = key == "theme";
        match self.registry.active_panel_mut().set_value(&key, &value) {
            Ok(old) => self
                .preview
                .apply_preview(section.as_deref(), &key, &value, &old),
            Err(error) => {
                tracing::warn!("could not update {key}: {error}");
                self.config_errors = Some(format!("Could not update setting: {error}"));
            }
        }
        if rebuild_dependent_form {
            self.form = None;
        }
        self.needs_redraw = true;
    }

    fn dispatch_content_event(&mut self, event: WidgetEvent) -> bool {
        if self.form.is_none()
            && self.registry.active_panel().requires_clean_state()
            && self.is_dirty()
        {
            self.config_errors =
                Some("Save or revert pending edits before using configuration history.".into());
            self.needs_redraw = true;
            return false;
        }

        let bounds = self.content_bounds();
        let (response, section) = if let Some(form) = &mut self.form {
            let response = form.event(&event, bounds);
            let section = match &response.action {
                Some(WidgetAction::ValueChanged { key, .. }) => form
                    .rows
                    .iter()
                    .find(|row| row.field.key == *key)
                    .and_then(|row| row.field.section.clone()),
                _ => None,
            };
            (response, section)
        } else {
            (self.registry.active_panel_mut().event(&event, bounds), None)
        };

        if response.consumed {
            self.needs_redraw = true;
        }
        if let Some(WidgetAction::ValueChanged { key, value }) = response.action {
            self.apply_value_change(key, value, section);
        }
        self.handle_external_config_change();
        response.consumed
    }

    fn handle_external_config_change(&mut self) {
        let Some(change) = self
            .registry
            .active_panel_mut()
            .take_external_config_change()
        else {
            return;
        };

        self.preview.commit();
        self.registry.reload_from_disk();
        self.palette = self.registry.current_palette();
        self.form = None;
        if change.reload_hyprland {
            if let Err(error) = self.preview.reload_hyprland() {
                tracing::warn!("could not reload Hyprland after history restore: {error}");
            }
        }
        self.config_errors = Some(change.message.clone());
        self.save_feedback = Some((std::time::Instant::now(), change.message));
        self.needs_redraw = true;
    }

    /// The form's event-receiving bounds — excludes the action bar (when dirty)
    /// and the error banner (when errors are present).
    fn content_bounds(&self) -> Rect {
        const PADDING: f32 = 16.0;
        let content_x = sidebar::SIDEBAR_WIDTH + PADDING;
        let is_dirty = self.is_dirty();
        let error_offset = if self.config_errors.is_some() {
            ERROR_BANNER_H
        } else {
            0.0
        };
        let bottom_reserve = if is_dirty { ACTION_BAR_H } else { 0.0 };
        Rect {
            x: content_x,
            y: PADDING + error_offset,
            width: (self.width as f32 - content_x - PADDING).max(0.0),
            height: (self.height as f32 - PADDING * 2.0 - error_offset - bottom_reserve).max(0.0),
        }
    }

    /// Rect of the action bar (only meaningful when `preview.is_dirty()`).
    fn action_bar_rect(&self) -> Rect {
        const PADDING: f32 = 16.0;
        let content_x = sidebar::SIDEBAR_WIDTH + PADDING;
        Rect {
            x: content_x,
            y: self.height as f32 - PADDING - ACTION_BAR_H,
            width: (self.width as f32 - content_x - PADDING).max(0.0),
            height: ACTION_BAR_H,
        }
    }

    fn save_btn_rect(&self) -> Rect {
        let bar = self.action_bar_rect();
        Rect {
            x: bar.x + bar.width - BTN_W,
            y: bar.y + (ACTION_BAR_H - BTN_H) / 2.0,
            width: BTN_W,
            height: BTN_H,
        }
    }

    fn revert_btn_rect(&self) -> Rect {
        let save = self.save_btn_rect();
        Rect {
            x: save.x - BTN_W - BTN_GAP,
            y: save.y,
            width: BTN_W,
            height: BTN_H,
        }
    }

    fn draw(&mut self, _qh: &QueueHandle<Self>) {
        let width = self.width;
        let height = self.height;
        if width == 0 || height == 0 {
            return;
        }

        // Rebuild form when panel, content width, or dirty state changes.
        const PADDING: f32 = 16.0;
        let content_x = sidebar::SIDEBAR_WIDTH;
        let content_w = (width as f32 - content_x - PADDING * 2.0).max(0.0);
        let active_idx = self.registry.active_index();

        let custom_layout = self.registry.active_panel().uses_custom_layout();
        if custom_layout {
            self.form = None;
            self.form_panel_idx = active_idx;
            self.form_content_width = content_w;
        } else if self.form.is_none()
            || active_idx != self.form_panel_idx
            || (content_w - self.form_content_width).abs() > 0.5
        {
            let mut form = self.registry.active_panel().build_form(content_w);
            let cb = self.content_bounds();
            form.set_viewport_height(cb.height);
            self.form = Some(form);
            self.form_panel_idx = active_idx;
            self.form_content_width = content_w;
        } else if self.form.is_some() {
            let cb = self.content_bounds();
            if let Some(f) = &mut self.form {
                f.set_viewport_height(cb.height);
            }
        }

        // Expire save feedback after two seconds.
        if self
            .save_feedback
            .as_ref()
            .is_some_and(|(saved_at, _)| saved_at.elapsed().as_secs() >= 2)
        {
            self.save_feedback = None;
            if self
                .config_errors
                .as_deref()
                .is_some_and(|message| message.starts_with("Saved"))
            {
                self.config_errors = None;
            }
        }

        // Render to a temporary pixmap first.
        let mut pixmap = match Pixmap::new(width, height) {
            Some(p) => p,
            None => return,
        };

        let palette = self.registry.current_palette();
        let is_dirty = self.is_dirty();
        let save_label = self
            .save_feedback
            .as_ref()
            .map_or("Save", |(_, message)| message.as_str());

        Self::render_to(
            &mut pixmap,
            &self.registry,
            &palette,
            &mut self.text_renderer,
            self.hover_panel,
            width,
            height,
            self.form.as_ref(),
            is_dirty,
            save_label,
            self.config_errors.as_deref(),
        );

        // Write to Wayland shared memory buffer.
        let stride = width as i32 * 4;
        let pool_size = stride as usize * height as usize;
        if self.pool.len() < pool_size {
            self.pool.resize(pool_size).expect("resize shm pool");
        }

        let (buffer, canvas) = self
            .pool
            .create_buffer(
                width as i32,
                height as i32,
                stride,
                wl_shm::Format::Argb8888,
            )
            .expect("create buffer");

        // Convert RGBA (tiny_skia) → BGRA (Wayland ARGB8888 on little-endian).
        let src = pixmap.data();
        for (dst, src) in canvas
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(src.as_chunks::<4>().0)
        {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }

        let surface = self.window.wl_surface();
        surface.attach(Some(buffer.wl_buffer()), 0, 0);
        surface.damage_buffer(0, 0, width as i32, height as i32);
        surface.commit();

        self.buffer = Some(buffer);
        self.needs_redraw = false;
    }

    #[allow(clippy::too_many_arguments)]
    fn render_to(
        pixmap: &mut Pixmap,
        registry: &PanelRegistry,
        palette: &Palette,
        text_renderer: &mut TextRenderer,
        hover_panel: Option<usize>,
        width: u32,
        height: u32,
        form: Option<&FormLayout>,
        is_dirty: bool,
        save_label: &str,
        config_errors: Option<&str>,
    ) {
        let bg = Color::from_hex(&palette.colors.background)
            .unwrap_or(Color::new(0.118, 0.118, 0.18, 1.0));
        let surface_c = Color::from_hex(&palette.colors.surface)
            .unwrap_or(Color::new(0.192, 0.196, 0.267, 1.0));
        let accent_c =
            Color::from_hex(&palette.colors.accent).unwrap_or(Color::new(0.537, 0.706, 0.98, 1.0));
        let fg = Color::from_hex(&palette.colors.foreground)
            .unwrap_or(Color::new(0.804, 0.839, 0.957, 1.0));
        let overlay_c = Color::from_hex(&palette.colors.overlay)
            .unwrap_or(Color::new(0.424, 0.439, 0.525, 1.0));
        let urgent_c =
            Color::from_hex(&palette.colors.urgent).unwrap_or(Color::new(0.953, 0.545, 0.659, 1.0));

        pixmap.fill(bg.to_skia());

        let panels = registry.available_panels();
        let font_size = (palette.fonts.size as f32).clamp(8.0, 32.0);

        let mut pm = pixmap.as_mut();
        sidebar::paint(
            &mut pm,
            text_renderer,
            &panels,
            registry.active_index(),
            hover_panel,
            surface_c,
            accent_c,
            fg,
            overlay_c,
            height as f32,
            font_size,
        );

        const PADDING: f32 = 16.0;
        let content_x = sidebar::SIDEBAR_WIDTH + PADDING;
        let content_width = width as f32 - content_x - PADDING;
        if content_width <= 0.0 {
            return;
        }

        // Error banner (top of content area).
        let error_offset = if let Some(errors) = config_errors {
            let saved = errors.starts_with("Saved");
            let banner_color = if saved { surface_c } else { urgent_c };
            let banner = Rect {
                x: content_x,
                y: PADDING,
                width: content_width,
                height: ERROR_BANNER_H,
            };
            fill_rounded_rect(
                &mut pm,
                banner.x,
                banner.y,
                banner.width,
                banner.height,
                4.0,
                banner_color,
            );
            let text_y = banner.y + (ERROR_BANNER_H - font_size * 1.2) / 2.0;
            let err_msg = if saved {
                format!("✓ {errors}")
            } else {
                format!("⚠ {errors}")
            };
            // Use a reborrow so text_renderer stays available after this block.
            text_renderer.draw_text(
                &mut pm,
                &err_msg,
                banner.x + 8.0,
                text_y,
                font_size - 2.0,
                if saved {
                    fg
                } else {
                    banner_color.contrasting_ink()
                },
                banner.width - 16.0,
            );
            ERROR_BANNER_H
        } else {
            0.0
        };

        // Form content area.  Use a block so the RenderContext borrow of
        // text_renderer is released before the action bar section below.
        let bottom_reserve = if is_dirty { ACTION_BAR_H } else { 0.0 };
        let form_h = height as f32 - PADDING * 2.0 - error_offset - bottom_reserve;
        if form_h > 0.0 {
            let bounds = Rect {
                x: content_x,
                y: PADDING + error_offset,
                width: content_width,
                height: form_h,
            };
            // Reborrow: ctx borrows text_renderer for this block only.
            let mut ctx = RenderContext {
                text: &mut *text_renderer,
                palette,
            };
            if let Some(f) = form {
                f.paint(bounds, &mut ctx, &mut pm);
            } else {
                registry.active_panel().paint(bounds, &mut pm, &mut ctx);
            }
            // ctx dropped here; reborrow of text_renderer ends.
        }

        // Action bar (bottom of content area, only when dirty).
        // text_renderer is available again after the form block.
        if is_dirty {
            let bar_y = height as f32 - PADDING - ACTION_BAR_H;
            let bar_w = content_width;

            fill_rounded_rect(
                &mut pm,
                content_x,
                bar_y,
                bar_w,
                ACTION_BAR_H,
                0.0,
                surface_c,
            );
            // Separator line at top of action bar.
            fill_rounded_rect(&mut pm, content_x, bar_y, bar_w, 1.0, 0.0, overlay_c);

            let btn_y = bar_y + (ACTION_BAR_H - BTN_H) / 2.0;
            let btn_text_y = btn_y + (BTN_H - font_size * 1.2) / 2.0;

            // Save button (accent background).
            let save_x = content_x + bar_w - BTN_W;
            fill_rounded_rect(&mut pm, save_x, btn_y, BTN_W, BTN_H, 6.0, accent_c);
            let (save_lbl_w, _) = text_renderer.measure_text(save_label, font_size, BTN_W);
            let save_text_x = save_x + (BTN_W - save_lbl_w) / 2.0;
            text_renderer.draw_text(
                &mut pm,
                save_label,
                save_text_x,
                btn_text_y,
                font_size,
                accent_c.contrasting_ink(),
                BTN_W,
            );

            // Revert button (slightly lighter surface background).
            let revert_x = save_x - BTN_W - BTN_GAP;
            let revert_bg = Color::new(
                (surface_c.r + 0.06).min(1.0),
                (surface_c.g + 0.06).min(1.0),
                (surface_c.b + 0.06).min(1.0),
                surface_c.a,
            );
            fill_rounded_rect(&mut pm, revert_x, btn_y, BTN_W, BTN_H, 6.0, revert_bg);
            let revert_label = "Revert";
            let (revert_lbl_w, _) = text_renderer.measure_text(revert_label, font_size, BTN_W);
            let revert_text_x = revert_x + (BTN_W - revert_lbl_w) / 2.0;
            text_renderer.draw_text(
                &mut pm,
                revert_label,
                revert_text_x,
                btn_text_y,
                font_size,
                fg,
                BTN_W,
            );
        }
    }

    // -----------------------------------------------------------------------
    // Save / Revert handlers
    // -----------------------------------------------------------------------

    fn handle_save(&mut self) {
        let hyprland_dirty = self.preview.is_dirty();
        let notices = match self.registry.save_all(hyprland_dirty) {
            Ok(notices) => notices,
            Err(error) => {
                let message = format!("Save failed: {error}");
                tracing::error!("{message}");
                self.config_errors = Some(message);
                self.needs_redraw = true;
                return;
            }
        };

        // Only successful writes may reload Hyprland or commit undo state.
        self.config_errors = None;
        if hyprland_dirty {
            match self.preview.reload_hyprland() {
                Ok(()) => {
                    self.config_errors = self.preview.check_config_errors();
                    if let Some(ref err) = self.config_errors {
                        tracing::warn!("config errors after save: {err}");
                    }
                }
                Err(_) => {
                    // Not running under Hyprland — skip error check.
                    self.config_errors = None;
                }
            }
        }
        self.preview.commit();
        self.palette = self.registry.current_palette();
        let message = if notices.is_empty() {
            "Saved".to_owned()
        } else {
            format!("Saved — {}", notices.join(" "))
        };
        if self.config_errors.is_none() {
            self.config_errors = Some(message.clone());
        }
        self.save_feedback = Some((std::time::Instant::now(), message));
        self.needs_redraw = true;
    }

    fn handle_revert(&mut self) {
        // Reverse IPC changes.
        if let Err(e) = self.preview.revert_all() {
            tracing::warn!("revert failed: {e}");
        }

        // Discard in-memory config mutations and sync render cache.
        self.registry.reload_from_disk();
        self.palette = self.registry.current_palette();

        // Force form rebuild so widgets show the reverted values.
        self.form = None;
        self.config_errors = None;
        self.needs_redraw = true;
    }
}

// ---------------------------------------------------------------------------
// SCTK trait implementations
// ---------------------------------------------------------------------------

impl CompositorHandler for HyprCubeApp {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_factor: i32,
    ) {
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
        if self.needs_redraw {
            self.draw(qh);
        }
    }
}

impl OutputHandler for HyprCubeApp {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }

    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }

    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }
}

impl ShmHandler for HyprCubeApp {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl SeatHandler for HyprCubeApp {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer && self.pointer.is_none() {
            if let Ok(pointer) = self.seat_state.get_pointer(qh, &seat) {
                self.pointer = Some(pointer);
            }
        }
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            if let Ok(keyboard) = self.seat_state.get_keyboard(qh, &seat, None) {
                self.keyboard = Some(keyboard);
            }
        }
    }

    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer {
            if let Some(pointer) = self.pointer.take() {
                pointer.release();
            }
        }
        if capability == Capability::Keyboard {
            if let Some(keyboard) = self.keyboard.take() {
                keyboard.release();
            }
        }
    }

    fn remove_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: wl_seat::WlSeat) {
    }
}

impl PointerHandler for HyprCubeApp {
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        _pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            match event.kind {
                PointerEventKind::Enter { .. } => {
                    self.pointer_x = event.position.0;
                    self.pointer_y = event.position.1;

                    if self.registry.active_panel().title() == "About"
                        && (self.pointer_x < sidebar::SIDEBAR_WIDTH as f64
                            || matches!(event.kind, PointerEventKind::Enter { .. }))
                    {
                        self.dispatch_content_event(WidgetEvent::PointerMove {
                            x: self.pointer_x as f32,
                            y: self.pointer_y as f32,
                        });
                    }
                    if self.pointer_x < sidebar::SIDEBAR_WIDTH as f64 {
                        let panel_count = self.registry.available_panels().len();
                        let new_hover = sidebar::hit_test(self.pointer_y as f32, panel_count);
                        if new_hover != self.hover_panel {
                            self.hover_panel = new_hover;
                            self.needs_redraw = true;
                        }
                    } else if self.hover_panel.is_some() {
                        self.hover_panel = None;
                        self.needs_redraw = true;
                    }
                }

                PointerEventKind::Motion { .. } => {
                    self.pointer_x = event.position.0;
                    self.pointer_y = event.position.1;

                    if self.registry.active_panel().title() == "About"
                        && (self.pointer_x < sidebar::SIDEBAR_WIDTH as f64
                            || matches!(event.kind, PointerEventKind::Enter { .. }))
                    {
                        self.dispatch_content_event(WidgetEvent::PointerMove {
                            x: self.pointer_x as f32,
                            y: self.pointer_y as f32,
                        });
                    }
                    if self.pointer_x < sidebar::SIDEBAR_WIDTH as f64 {
                        let panel_count = self.registry.available_panels().len();
                        let new_hover = sidebar::hit_test(self.pointer_y as f32, panel_count);
                        if new_hover != self.hover_panel {
                            self.hover_panel = new_hover;
                            self.needs_redraw = true;
                        }
                    } else {
                        if self.hover_panel.is_some() {
                            self.hover_panel = None;
                            self.needs_redraw = true;
                        }
                        self.dispatch_content_event(WidgetEvent::PointerMove {
                            x: self.pointer_x as f32,
                            y: self.pointer_y as f32,
                        });
                    }
                }

                PointerEventKind::Press { button, .. } => {
                    if button == 0x110 {
                        let px = self.pointer_x as f32;
                        let py = self.pointer_y as f32;

                        if self.pointer_x < sidebar::SIDEBAR_WIDTH as f64 {
                            let panel_count = self.registry.available_panels().len();
                            if let Some(idx) = sidebar::hit_test(py, panel_count) {
                                self.registry.set_active(idx);
                                self.config.last_panel = idx;
                                self.form = None; // rebuild
                                self.needs_redraw = true;
                            }
                            continue;
                        }

                        // Action bar buttons (only visible when dirty).
                        if self.is_dirty() {
                            if self.save_btn_rect().contains(px, py) {
                                self.handle_save();
                                continue;
                            }
                            if self.revert_btn_rect().contains(px, py) {
                                self.handle_revert();
                                continue;
                            }
                        }

                        self.dispatch_content_event(WidgetEvent::PointerDown { x: px, y: py });
                    }
                }

                PointerEventKind::Release { button, .. } => {
                    if button == 0x110 && self.pointer_x >= sidebar::SIDEBAR_WIDTH as f64 {
                        let px = self.pointer_x as f32;
                        let py = self.pointer_y as f32;

                        self.dispatch_content_event(WidgetEvent::PointerUp { x: px, y: py });
                    }
                }

                PointerEventKind::Axis { vertical, .. } => {
                    if self.pointer_x >= sidebar::SIDEBAR_WIDTH as f64 {
                        self.dispatch_content_event(WidgetEvent::Scroll {
                            dx: 0.0,
                            dy: vertical.absolute as f32,
                        });
                    }
                }

                PointerEventKind::Leave { .. } => {
                    if self.registry.active_panel().title() == "About" {
                        self.dispatch_content_event(WidgetEvent::PointerMove { x: -1., y: -1. });
                    }
                    if self.hover_panel.is_some() {
                        self.hover_panel = None;
                        self.needs_redraw = true;
                    }
                }
            }
        }

        if self.needs_redraw {
            self.draw(qh);
        }
    }
}

impl KeyboardHandler for HyprCubeApp {
    fn enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _surface: &wl_surface::WlSurface,
        _serial: u32,
        _raw: &[u32],
        _keysyms: &[Keysym],
    ) {
    }

    fn leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _surface: &wl_surface::WlSurface,
        _serial: u32,
    ) {
    }

    fn press_key(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        event: KeyEvent,
    ) {
        // F6 cycles the sidebar without taking focus from a text editor on Tab.
        if event.keysym.raw() == 0xffc3 {
            let idx = (self.registry.active_index() + 1) % self.registry.len();
            self.registry.set_active(idx);
            self.config.last_panel = idx;
            self.form = None;
            self.needs_redraw = true;
            self.draw(qh);
            return;
        }
        if self.ctrl_down && event.keysym.raw() == u32::from(b's') && self.is_dirty() {
            self.handle_save();
            self.draw(qh);
            return;
        }
        let key_name = keysym_name(event.keysym.raw());
        let utf8 = event.utf8.clone();

        let handled = self.dispatch_content_event(WidgetEvent::KeyPress {
            key: key_name,
            utf8,
        });
        if !handled && event.keysym.raw() == 0xff1b {
            self.exit = true;
            return;
        }

        if self.needs_redraw {
            self.draw(qh);
        }
    }

    fn repeat_key(
        &mut self,
        conn: &Connection,
        qh: &QueueHandle<Self>,
        keyboard: &wl_keyboard::WlKeyboard,
        serial: u32,
        event: KeyEvent,
    ) {
        self.press_key(conn, qh, keyboard, serial, event);
    }

    fn release_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        _event: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        modifiers: Modifiers,
        _raw_modifiers: smithay_client_toolkit::seat::keyboard::RawModifiers,
        _layout: u32,
    ) {
        self.ctrl_down = modifiers.ctrl;
    }
}

impl WindowHandler for HyprCubeApp {
    fn request_close(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _window: &Window) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        _window: &Window,
        configure: WindowConfigure,
        _serial: u32,
    ) {
        let (new_w, new_h) = configure.new_size;
        if let (Some(w), Some(h)) = (new_w, new_h) {
            self.width = w.get();
            self.height = h.get();
        }

        self.first_configure = false;
        self.needs_redraw = true;
        self.draw(qh);
    }
}

impl ProvidesRegistryState for HyprCubeApp {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

delegate_dispatch2!(HyprCubeApp);
delegate_registry!(HyprCubeApp);

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

pub fn run(
    registry: PanelRegistry,
    preview: PreviewEngine,
    config: AppConfig,
) -> Result<AppConfig, WaylandError> {
    let conn = Connection::connect_to_env().map_err(|_| WaylandError::NoWayland)?;

    let (globals, mut event_queue) =
        registry_queue_init::<HyprCubeApp>(&conn).map_err(|e| WaylandError::Init(e.to_string()))?;
    let qh = event_queue.handle();

    let compositor_state =
        CompositorState::bind(&globals, &qh).map_err(|e| WaylandError::Init(e.to_string()))?;
    let xdg_shell = XdgShell::bind(&globals, &qh).map_err(|e| WaylandError::Init(e.to_string()))?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| WaylandError::Init(e.to_string()))?;

    let surface = compositor_state.create_surface(&qh);
    let window = xdg_shell.create_window(surface, WindowDecorations::ServerDefault, &qh);
    window.set_title("HyprCube");
    window.set_app_id("org.hyprcube.HyprCube");
    window.set_min_size(Some((400, 300)));

    let width = config.window_width;
    let height = config.window_height;

    let pool = SlotPool::new(width as usize * height as usize * 4, &shm)
        .map_err(|e| WaylandError::Init(e.to_string()))?;

    window.wl_surface().commit();

    // Get the initial palette from the registry before moving it.
    let palette = registry.current_palette();

    let mut app = HyprCubeApp {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        _compositor_state: compositor_state,
        _xdg_shell: xdg_shell,
        shm,
        window,
        pool,
        buffer: None,
        registry,
        preview,
        config,
        palette,
        text_renderer: TextRenderer::new(),
        width,
        height,
        ctrl_down: false,
        needs_redraw: true,
        first_configure: true,
        exit: false,
        form: None,
        form_panel_idx: usize::MAX,
        form_content_width: 0.0,
        pointer: None,
        pointer_x: 0.0,
        pointer_y: 0.0,
        hover_panel: None,
        keyboard: None,
        save_feedback: None,
        config_errors: None,
    };

    tracing::info!("wayland window opened ({width}×{height})");

    loop {
        event_queue
            .blocking_dispatch(&mut app)
            .map_err(|e| WaylandError::Dispatch(e.to_string()))?;
        if app.exit {
            tracing::info!("closing window");
            break;
        }
    }

    Ok(app.config)
}
