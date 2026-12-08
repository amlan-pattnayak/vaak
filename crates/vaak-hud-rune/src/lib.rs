//! Tally floating pill overlay + Windows system tray powered by Rune (CPU-only, zero VRAM).
//! Compiled only on Windows; Linux/macOS targets skip Rune completely.

#[cfg(windows)]
mod win {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use rune::{
        Align, App, AppHandle, AppSpec, Color, Cx, El, KeyPolicy, Live, OverlayHandle,
        OverlayInput, OverlayOptions, OverlaySpec, RendererKind, ScreenEdge, Tray, TrayEvent,
        TrayIcon, TrayItem, TraySpec, col, el, row, text,
    };
    use vaak_core::config::HudConfig;
    use vaak_core::ports::{HudOverlay, HudState};

    /// Transparent click-through overlay canvas width; the pill inside auto-sizes and centers.
    const OVERLAY_W: f32 = 720.0;
    const PILL_H: f32 = 44.0;
    const METER_W: f32 = 56.0;
    const PEAK_W: f32 = 3.0;
    /// The busy sweep (warming and writing): an 18 px segment that eases across the meter track and back, 0.9 s
    /// each way, the same numbers as the settings preview's `sweep` (`apps/vaak-settings/src/index.css`).
    const SWEEP_W: f32 = 18.0;
    const SWEEP_LEG_S: f32 = 0.9;

    /// Converts 8-bit sRGB channels to Rune's linear-light `Color`.
    fn srgb(r: u8, g: u8, b: u8, a: f32) -> Color {
        fn to_lin(c: u8) -> f32 {
            let s = c as f32 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        Color {
            r: to_lin(r),
            g: to_lin(g),
            b: to_lin(b),
            a,
        }
    }

    // Tally pill tokens from `apps/vaak-settings/styles/vaak-theme.css`.
    fn pill_ground() -> Color {
        srgb(0x14, 0x15, 0x18, 0.96)
    }
    fn pill_ink() -> Color {
        srgb(0xee, 0xef, 0xf1, 1.0)
    }
    fn pill_muted() -> Color {
        srgb(0x9a, 0x9c, 0xa3, 1.0)
    }
    fn pill_live() -> Color {
        srgb(0xf2, 0x46, 0x3a, 1.0)
    }
    fn pill_level() -> Color {
        srgb(0x3c, 0xcb, 0x6b, 1.0)
    }
    fn pill_cloud() -> Color {
        srgb(0xf0, 0xa5, 0x31, 1.0)
    }
    fn pill_edge() -> Color {
        Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.10,
        }
    }

    /// Actions emitted by the Rune system tray menu.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum TrayAction {
        OpenSettings,
        TogglePause,
        ReplayLast,
        Quit,
    }

    #[derive(Clone, PartialEq)]
    enum PillPhase {
        Warming,
        Listening,
        Processing,
        Done,
        Warning,
    }

    struct PillModel {
        phase: PillPhase,
        status_text: String,
        target: String,
        mode: String,
        cloud: bool,
        show_app: bool,
        show_mode: bool,
        level: Live<f32>,
        peak_offset: Live<[f32; 2]>,
        peak_opacity: Live<f32>,
        peak_color: Live<Color>,
        sweep_offset: Live<[f32; 2]>,
    }

    fn pill_view(s: &PillModel, _: &mut Cx<PillModel>) -> El {
        let lamp_color = match s.phase {
            PillPhase::Warming => pill_muted(),
            PillPhase::Listening => pill_live(),
            PillPhase::Processing => pill_muted(),
            PillPhase::Done => pill_level(),
            PillPhase::Warning => pill_ink(),
        };

        let lamp = match s.phase {
            PillPhase::Done => text("✓").color(lamp_color),
            PillPhase::Warning => text("▲").color(lamp_color),
            _ => el().key("lamp").size(8.0, 8.0).radius(4.0).fill(lamp_color),
        };

        let mut content = row()
            .key("pill")
            .h_full()
            .radius(PILL_H / 2.0)
            .fill(pill_ground())
            .border(1.0, pill_edge())
            .padding(14.0)
            .gap(10.0)
            .items_center()
            .child(lamp);

        if s.phase == PillPhase::Listening {
            let meter = el()
                .key("meter-track")
                .size(METER_W, 6.0)
                .radius(3.0)
                .fill(pill_ink().alpha(0.14))
                .child(
                    el().key("meter-fill")
                        .absolute(0.0, 0.0)
                        .size(METER_W, 6.0)
                        .radius(3.0)
                        .fill(pill_level())
                        .origin(0.0, 0.5)
                        .live_w_frac(&s.level),
                )
                .child(
                    el().key("meter-peak")
                        .absolute(0.0, 0.0)
                        .size(PEAK_W, 6.0)
                        .radius(1.5)
                        .live_fill(&s.peak_color)
                        .live_opacity(&s.peak_opacity)
                        .live_offset(&s.peak_offset),
                );
            content = content.child(meter);
        } else if matches!(s.phase, PillPhase::Warming | PillPhase::Processing) {
            // Something is happening that has no level to show: a segment sweeps the same track.
            let sweep = el()
                .key("meter-track")
                .size(METER_W, 6.0)
                .radius(3.0)
                .fill(pill_ink().alpha(0.14))
                .child(
                    el().key("meter-sweep")
                        .absolute(0.0, 0.0)
                        .size(SWEEP_W, 6.0)
                        .radius(3.0)
                        .fill(pill_ink().alpha(0.55))
                        .live_offset(&s.sweep_offset),
                );
            content = content.child(sweep);
        }

        content = content.child(text(s.status_text.clone()).color(pill_ink()));

        if s.show_app && !s.target.is_empty() && matches!(s.phase, PillPhase::Listening | PillPhase::Processing) {
            content = content.child(
                row()
                    .key("badge-app")
                    .radius(6.0)
                    .fill(pill_ink().alpha(0.08))
                    .padding(6.0)
                    .child(text(format!("▣ {}", s.target)).color(pill_muted())),
            );
        }

        if s.show_mode && !s.mode.is_empty() && matches!(s.phase, PillPhase::Listening | PillPhase::Processing) {
            let badge_color = if s.cloud { pill_cloud() } else { pill_muted() };
            let badge_fill = if s.cloud {
                pill_cloud().alpha(0.14)
            } else {
                pill_ink().alpha(0.08)
            };
            let label = if s.cloud {
                format!("✦ {} · CLOUD", s.mode)
            } else {
                format!("✦ {}", s.mode)
            };
            content = content.child(
                row()
                    .key("badge-mode")
                    .radius(6.0)
                    .fill(badge_fill)
                    .padding(6.0)
                    .child(text(label).color(badge_color)),
            );
        }

        col().w_full().h_full().center().child(content)
    }

    struct Host;
    fn host_init() -> Host {
        Host
    }
    fn host_view(_: &Host, _: &mut Cx<Host>) -> El {
        el()
    }

    /// What the tray's bindu shows. It mirrors the pill's lamp (`pill_view`), and stays after the pill hides:
    /// green when ready, grey while warming or writing, red while listening, ink for a warning. While dictation is
    /// paused, a ready lamp becomes a hollow grey ring, like the settings window's "off" lamp.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum TrayLamp {
        Ready,
        Warming,
        Live,
        Writing,
        Warning,
        Paused,
    }

    impl TrayLamp {
        fn of(state: &HudState) -> Self {
            match state {
                HudState::Hidden | HudState::Done { .. } => TrayLamp::Ready,
                HudState::WarmingGpu => TrayLamp::Warming,
                HudState::Listening { .. } => TrayLamp::Live,
                HudState::Processing { .. } => TrayLamp::Writing,
                HudState::Warning { .. } => TrayLamp::Warning,
            }
        }

        /// sRGB of the pill tokens above (`pill_level`, `pill_muted`, `pill_live`, `pill_ink`).
        fn rgb(self) -> [u8; 3] {
            match self {
                TrayLamp::Ready => [0x3c, 0xcb, 0x6b],
                TrayLamp::Warming | TrayLamp::Writing | TrayLamp::Paused => [0x9a, 0x9c, 0xa3],
                TrayLamp::Live => [0xf2, 0x46, 0x3a],
                TrayLamp::Warning => [0xee, 0xef, 0xf1],
            }
        }
    }

    /// The tray and what it shows. `set_icon` runs only when the shown lamp changes, because `Listening`
    /// arrives on every level update.
    struct TrayLampState {
        tray: Tray,
        hud: TrayLamp,
        paused: bool,
        shown: TrayLamp,
    }

    /// The 32×32 tray icon: vaak's व. tile (graphite tile, paper व) with its bindu painted for `lamp`.
    /// `tray-32.rgba` is the tile and व without the dot, as straight RGBA, exported with the dot's geometry below
    /// by `docs/brand/src/export_assets.py` (the small master, made for 16–32 px). Re-export both together.
    fn make_tray_icon(lamp: TrayLamp) -> TrayIcon {
        const SIZE: usize = 32;
        // A wrong-sized asset fails to compile here rather than drawing garbage.
        static TILE: &[u8; SIZE * SIZE * 4] = include_bytes!("../assets/tray-32.rgba");
        const DOT_CX: f32 = 24.837;
        const DOT_CY: f32 = 20.831;
        const DOT_R: f32 = 3.038;
        const RING_W: f32 = 1.4;
        let [dot_r, dot_g, dot_b] = lamp.rgb();
        let mut rgba = TILE.to_vec();
        for y in 0..SIZE {
            for x in 0..SIZE {
                // pixel (x, y) covers [x, x+1); measure from its centre, with a one-pixel antialiased edge
                let dx = x as f32 + 0.5 - DOT_CX;
                let dy = y as f32 + 0.5 - DOT_CY;
                let d = (dx * dx + dy * dy).sqrt();
                let disc = |r: f32| (r + 0.5 - d).clamp(0.0, 1.0);
                let cover = if lamp == TrayLamp::Paused { disc(DOT_R) - disc(DOT_R - RING_W) } else { disc(DOT_R) };
                if cover <= 0.0 {
                    continue;
                }
                let idx = (y * SIZE + x) * 4;
                for (k, c) in [dot_r, dot_g, dot_b].into_iter().enumerate() {
                    let under = rgba[idx + k] as f32;
                    rgba[idx + k] = (c as f32 * cover + under * (1.0 - cover)).round() as u8;
                }
                rgba[idx + 3] = rgba[idx + 3].max((cover * 255.0).round() as u8);
            }
        }
        TrayIcon::rgba(SIZE as u32, SIZE as u32, rgba)
    }

    /// Thread-safe handle implementing `HudOverlay` over Rune's `OverlayHandle<PillModel>`.
    pub struct RunePillHud {
        overlay: OverlayHandle<PillModel>,
        visible: AtomicBool,
        listening: Arc<AtomicBool>,
        /// Warming or writing: the ballistics thread moves the sweep only while this is set.
        busy: Arc<AtomicBool>,
        target_rms_bits: Arc<AtomicU32>,
        show_app: AtomicBool,
        show_mode: AtomicBool,
        app_handle: AppHandle<Host>,
        /// `None` when the tray could not be created; the pill still works.
        tray: Option<Mutex<TrayLampState>>,
    }

    impl RunePillHud {
        pub fn update_hud_config(&self, cfg: &HudConfig) {
            self.show_app.store(cfg.show_app, Ordering::Relaxed);
            self.show_mode.store(cfg.show_mode, Ordering::Relaxed);
            let edge = if cfg.position == "top" {
                ScreenEdge::Top
            } else {
                ScreenEdge::Bottom
            };
            self.overlay.place(edge, 18.0);
        }

        pub fn quit(&self) {
            self.app_handle.quit();
        }

        /// Shows paused dictation in the tray (a hollow ring while nothing else is happening).
        pub fn set_paused(&self, paused: bool) {
            self.refresh_tray(|t| t.paused = paused);
        }

        fn refresh_tray(&self, change: impl FnOnce(&mut TrayLampState)) {
            let Some(tray) = &self.tray else { return };
            let mut t = tray.lock().unwrap_or_else(|e| e.into_inner());
            change(&mut t);
            let want = if t.paused && t.hud == TrayLamp::Ready { TrayLamp::Paused } else { t.hud };
            if want != t.shown && t.tray.set_icon(make_tray_icon(want)).is_ok() {
                t.shown = want;
            }
        }
    }

    impl HudOverlay for RunePillHud {
        fn set_state(&self, state: HudState) {
            self.refresh_tray(|t| t.hud = TrayLamp::of(&state));
            self.busy.store(
                matches!(state, HudState::WarmingGpu | HudState::Processing { .. }),
                Ordering::Relaxed,
            );
            let show_app = self.show_app.load(Ordering::Relaxed);
            let show_mode = self.show_mode.load(Ordering::Relaxed);
            match state {
                HudState::Hidden => {
                    self.listening.store(false, Ordering::Relaxed);
                    self.target_rms_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
                    if self.visible.swap(false, Ordering::Relaxed) {
                        self.overlay.fade_out(Duration::from_millis(160));
                    }
                }
                HudState::WarmingGpu => {
                    self.listening.store(false, Ordering::Relaxed);
                    self.overlay.update(move |s: &mut PillModel, _| {
                        s.phase = PillPhase::Warming;
                        s.status_text = "Loading models".to_string();
                        s.target.clear();
                        s.mode.clear();
                        s.cloud = false;
                        s.show_app = show_app;
                        s.show_mode = show_mode;
                    });
                    if !self.visible.swap(true, Ordering::Relaxed) {
                        self.overlay.fade_in(Duration::from_millis(180));
                    }
                }
                HudState::Listening {
                    target_badge,
                    mode_badge,
                    cloud_active,
                    rms,
                } => {
                    // Scale raw RMS to 0..1 studio meter range.
                    let norm = (rms * 5.5).clamp(0.0, 1.0);
                    self.target_rms_bits.store(norm.to_bits(), Ordering::Relaxed);
                    let was_listening = self.listening.swap(true, Ordering::Relaxed);
                    if !was_listening {
                        self.overlay.update(move |s: &mut PillModel, _| {
                            s.phase = PillPhase::Listening;
                            s.status_text = "Listening".to_string();
                            s.target = target_badge;
                            s.mode = mode_badge;
                            s.cloud = cloud_active;
                            s.show_app = show_app;
                            s.show_mode = show_mode;
                        });
                    }
                    if !self.visible.swap(true, Ordering::Relaxed) {
                        self.overlay.fade_in(Duration::from_millis(180));
                    }
                }
                HudState::Processing {
                    target_badge,
                    mode_badge,
                    cloud_active,
                } => {
                    self.listening.store(false, Ordering::Relaxed);
                    self.target_rms_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
                    self.overlay.update(move |s: &mut PillModel, _| {
                        s.phase = PillPhase::Processing;
                        s.status_text = "Writing".to_string();
                        s.target = target_badge;
                        s.mode = mode_badge;
                        s.cloud = cloud_active;
                        s.show_app = show_app;
                        s.show_mode = show_mode;
                    });
                    if !self.visible.swap(true, Ordering::Relaxed) {
                        self.overlay.fade_in(Duration::from_millis(180));
                    }
                }
                HudState::Done { preview } => {
                    self.listening.store(false, Ordering::Relaxed);
                    let short = if preview.chars().count() > 28 {
                        let s: String = preview.chars().take(28).collect();
                        format!("{s}…")
                    } else {
                        preview
                    };
                    self.overlay.update(move |s: &mut PillModel, _| {
                        s.phase = PillPhase::Done;
                        s.status_text = short;
                        s.target.clear();
                        s.mode.clear();
                        s.cloud = false;
                        s.show_app = show_app;
                        s.show_mode = show_mode;
                    });
                    if !self.visible.swap(true, Ordering::Relaxed) {
                        self.overlay.fade_in(Duration::from_millis(180));
                    }
                }
                HudState::Warning { message } => {
                    self.listening.store(false, Ordering::Relaxed);
                    self.overlay.update(move |s: &mut PillModel, _| {
                        s.phase = PillPhase::Warning;
                        s.status_text = message;
                        s.target.clear();
                        s.mode.clear();
                        s.cloud = false;
                        s.show_app = show_app;
                        s.show_mode = show_mode;
                    });
                    if !self.visible.swap(true, Ordering::Relaxed) {
                        self.overlay.fade_in(Duration::from_millis(180));
                    }
                }
            }
        }
    }

    /// Runs the Rune main-thread event loop (overlay pill + system tray) and hands `Arc<RunePillHud>`
    /// to `on_ready` on a worker thread. Blocks until `hud.quit()` or Tray Quit is selected.
    pub fn run_rune_host<F, T>(hud_cfg: HudConfig, on_tray: T, on_ready: F)
    where
        F: FnOnce(Arc<RunePillHud>) + Send + 'static,
        T: Fn(TrayAction) + Send + Sync + 'static,
    {
        let level = Live::new(0.0f32);
        let peak_offset = Live::new([0.0f32, 0.0f32]);
        let peak_opacity = Live::new(0.0f32);
        let peak_color = Live::new(pill_level());
        let sweep_offset = Live::new([0.0f32, 0.0f32]);

        let mut app = App::new(AppSpec::new("vaak", (1.0, 1.0), host_init, host_view))
            .windowless()
            .keep_running();

        let edge = if hud_cfg.position == "top" {
            ScreenEdge::Top
        } else {
            ScreenEdge::Bottom
        };
        let spec = OverlaySpec {
            edge,
            margin: 18.0,
            align: Align::Center,
            ..OverlaySpec::new("vaak pill", (OVERLAY_W, PILL_H), pill_view)
        };

        let overlay = app.overlay(
            spec.options(OverlayOptions {
                input: OverlayInput::None,
                keys: KeyPolicy::None,
                prewarm: true,
                exclude_from_capture: false,
                ..Default::default()
            })
            .renderer(RendererKind::Cpu),
            PillModel {
                phase: PillPhase::Warming,
                status_text: "Loading models".to_string(),
                target: String::new(),
                mode: String::new(),
                cloud: false,
                show_app: hud_cfg.show_app,
                show_mode: hud_cfg.show_mode,
                level: level.clone(),
                peak_offset: peak_offset.clone(),
                peak_opacity: peak_opacity.clone(),
                peak_color: peak_color.clone(),
                sweep_offset: sweep_offset.clone(),
            },
        );

        let app_handle = app.handle();
        let tray_quit = app.handle();
        let on_tray = Arc::new(on_tray);
        let tray_cb = Arc::clone(&on_tray);
        let tray_spec = TraySpec::new("dev.vaak.daemon", "vaak", make_tray_icon(TrayLamp::Ready))
            .tooltip("vaak — Hold Right Alt to dictate")
            .menu(vec![
                TrayItem::action("settings", "Open Settings…"),
                TrayItem::action("replay", "Replay Last Dictation (Copy)"),
                TrayItem::Separator,
                TrayItem::check("pause", "Pause Dictation", false),
                TrayItem::Separator,
                TrayItem::action("quit", "Quit vaak"),
            ]);

        let tray = Tray::new(tray_spec, move |ev| match ev {
            TrayEvent::Activate { .. } => tray_cb(TrayAction::OpenSettings),
            TrayEvent::Menu(id) => match id.as_str() {
                "settings" => tray_cb(TrayAction::OpenSettings),
                "pause" => tray_cb(TrayAction::TogglePause),
                "replay" => tray_cb(TrayAction::ReplayLast),
                "quit" => {
                    tray_cb(TrayAction::Quit);
                    tray_quit.quit();
                }
                _ => {}
            },
            _ => {}
        })
        .ok();

        let listening = Arc::new(AtomicBool::new(false));
        let busy = Arc::new(AtomicBool::new(false));
        let target_rms_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));

        // 60 Hz broadcast-meter ballistics thread (12 ms rise / 300 ms fall + 3 px peak held 0.7 s).
        let ballistics_listening = Arc::clone(&listening);
        let ballistics_rms = Arc::clone(&target_rms_bits);
        let ballistics_busy = Arc::clone(&busy);
        std::thread::spawn(move || {
            let mut sweep_t = 0.0f32;
            let mut lvl = 0.0f32;
            let mut peak = 0.0f32;
            let mut held = 0.0f32;
            let mut last = Instant::now();
            loop {
                std::thread::sleep(Duration::from_millis(16));
                let dt = last.elapsed().as_secs_f32().min(0.05);
                last = Instant::now();
                if ballistics_busy.load(Ordering::Relaxed) {
                    // ease-in-out across the track and back, a leg every SWEEP_LEG_S
                    sweep_t = (sweep_t + dt) % (2.0 * SWEEP_LEG_S);
                    let u = (1.0 - (std::f32::consts::PI * sweep_t / SWEEP_LEG_S).cos()) / 2.0;
                    sweep_offset.set([u * (METER_W - SWEEP_W), 0.0]);
                } else {
                    sweep_t = 0.0;
                }
                if !ballistics_listening.load(Ordering::Relaxed) {
                    if lvl > 0.0 || peak > 0.0 {
                        lvl = 0.0;
                        peak = 0.0;
                        held = 0.0;
                        level.set(0.0);
                        peak_opacity.set(0.0);
                    }
                    continue;
                }
                let x = f32::from_bits(ballistics_rms.load(Ordering::Relaxed));
                let tau = if x > lvl { 0.012 } else { 0.300 };
                lvl += (x - lvl) * (dt / tau).min(1.0);
                if lvl >= peak {
                    peak = lvl;
                    held = 0.0;
                } else {
                    held += dt;
                    if held > 0.7 {
                        peak = (peak - dt * 0.8).max(lvl);
                    }
                }
                level.set(lvl.max(0.03));
                let px = (peak * METER_W - PEAK_W).clamp(0.0, METER_W - PEAK_W);
                peak_offset.set([px, 0.0]);
                peak_opacity.set(if peak > 0.06 { 1.0 } else { 0.0 });
                peak_color.set(if peak > 6.0 / 7.0 {
                    pill_ink()
                } else {
                    pill_level()
                });
            }
        });

        let hud = Arc::new(RunePillHud {
            overlay,
            visible: AtomicBool::new(false),
            listening,
            busy,
            target_rms_bits,
            show_app: AtomicBool::new(hud_cfg.show_app),
            show_mode: AtomicBool::new(hud_cfg.show_mode),
            app_handle,
            tray: tray.map(|tray| {
                Mutex::new(TrayLampState { tray, hud: TrayLamp::Ready, paused: false, shown: TrayLamp::Ready })
            }),
        });

        std::thread::spawn(move || {
            on_ready(hud);
        });

        app.run();
    }
}

#[cfg(windows)]
pub use win::{run_rune_host, RunePillHud, TrayAction};
