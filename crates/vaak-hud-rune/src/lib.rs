//! Tally floating pill overlay + system tray powered by Rune (CPU-only, zero VRAM).
//! Compiled on Windows and Linux (Wayland layer-shell / X11 overlay + StatusNotifierItem tray).

#[cfg(any(windows, target_os = "linux"))]
mod host {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use rune::{
        Align, App, AppHandle, AppSpec, Color, Cx, El, Icon, KeyPolicy, Live, OverlayHandle,
        OverlayInput, OverlayOptions, OverlaySpec, RendererKind, ScreenEdge, Shadow, TextStyle,
        Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, col, el, icon, row, text,
    };
    use vaak_core::command_list::{
        CommandPanel, FullLine, SpokenCommand, SpokenPart, FULL_COLUMN_LINES, MORE_WORD, SHORT_ROWS,
    };
    use vaak_core::config::HudConfig;
    use vaak_core::ports::{HudOverlay, HudState};

    /// Transparent click-through overlay canvas; padded vertically so the ceramic drop shadow never clips.
    const OVERLAY_W: f32 = 760.0;
    const OVERLAY_H: f32 = 96.0;
    const OVERLAY_MARGIN: f32 = 0.0;
    const PILL_H: f32 = 44.0;
    const METER_W: f32 = 56.0;
    const PEAK_W: f32 = 3.0;
    /// The busy sweep (warming and writing): an 18 px segment that eases across the meter track and back, 0.9 s
    /// each way, the same numbers as the settings preview's `sweep` (`apps/vaak-settings/src/index.css`).
    const SWEEP_W: f32 = 18.0;
    const SWEEP_LEG_S: f32 = 0.9;

    // Exact Phosphor bold SVG glyphs (256×256 viewBox), matching `apps/vaak-settings/src/components/pill.tsx`.
    static ICON_APP_WINDOW: Icon = Icon {
        name: "vaak-app-window",
        view: 256.0,
        body: r#"<path d="M216,36H40A20,20,0,0,0,20,56V200a20,20,0,0,0,20,20H216a20,20,0,0,0,20-20V56A20,20,0,0,0,216,36Zm-4,160H44V60H212ZM60,92a16,16,0,1,1,16,16A16,16,0,0,1,60,92Zm48,0a16,16,0,1,1,16,16A16,16,0,0,1,108,92Z" fill="currentColor"/>"#,
    };
    static ICON_MAGIC_WAND: Icon = Icon {
        name: "vaak-magic-wand",
        view: 256.0,
        body: r#"<path d="M252,152a12,12,0,0,1-12,12H228v12a12,12,0,0,1-24,0V164H192a12,12,0,0,1,0-24h12V128a12,12,0,0,1,24,0v12h12A12,12,0,0,1,252,152ZM56,76H68V88a12,12,0,0,0,24,0V76h12a12,12,0,1,0,0-24H92V40a12,12,0,0,0-24,0V52H56a12,12,0,0,0,0,24ZM184,188h-4v-4a12,12,0,0,0-24,0v4h-4a12,12,0,0,0,0,24h4v4a12,12,0,0,0,24,0v-4h4a12,12,0,0,0,0-24ZM222.14,82.83,82.82,222.14a20,20,0,0,1-28.28,0L33.85,201.46a20,20,0,0,1,0-28.29L173.17,33.86a20,20,0,0,1,28.28,0l20.69,20.68A20,20,0,0,1,222.14,82.83ZM159,112,144,97,53.65,187.31l15,15Zm43.31-43.31-15-15L161,80l15,15Z" fill="currentColor"/>"#,
    };
    static ICON_CHECK: Icon = Icon {
        name: "vaak-check",
        view: 256.0,
        body: r#"<path d="M232.49,80.49l-128,128a12,12,0,0,1-17,0l-56-56a12,12,0,1,1,17-17L96,183,215.51,63.51a12,12,0,0,1,17,17Z" fill="currentColor"/>"#,
    };
    static ICON_WARNING: Icon = Icon {
        name: "vaak-warning",
        view: 256.0,
        body: r#"<path d="M240.26,186.1,152.81,34.23h0a28.74,28.74,0,0,0-49.62,0L15.74,186.1a27.45,27.45,0,0,0,0,27.71A28.31,28.31,0,0,0,40.55,228h174.9a28.31,28.31,0,0,0,24.79-14.19A27.45,27.45,0,0,0,240.26,186.1Zm-20.8,15.7a4.46,4.46,0,0,1-4,2.2H40.55a4.46,4.46,0,0,1-4-2.2,3.56,3.56,0,0,1,0-3.73L124,46.2a4.77,4.77,0,0,1,8,0l87.44,151.87A3.56,3.56,0,0,1,219.46,201.8ZM116,136V104a12,12,0,0,1,24,0v32a12,12,0,0,1-24,0Zm28,40a16,16,0,1,1-16-16A16,16,0,0,1,144,176Z" fill="currentColor"/>"#,
    };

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

    // Tally Ceramic pill palettes (light & dark), synced 1:1 with `apps/vaak-settings/styles/vaak-theme.css`.
    #[derive(Clone, Copy)]
    struct PillPalette {
        grad_top: Color,
        grad_bottom: Color,
        edge: Color,
        inset_top: Color,
        inset_bottom: Color,
        shadow_far: Color,
        shadow_near: Color,
        ink: Color,
        muted: Color,
        live: Color,
        live_ring: Color,
        level: Color,
        cloud: Color,
        cloud_ink: Color,
        meter_track: Color,
        meter_inset: Color,
        meter_sweep: Color,
        badge_top: Color,
        badge_bottom: Color,
        badge_border: Color,
        badge_highlight: Color,
        cloud_fill: Color,
        cloud_border: Color,
    }

    impl PillPalette {
        fn for_theme(light: bool) -> Self {
            if light {
                Self {
                    grad_top: srgb(0xff, 0xff, 0xff, 1.0),
                    grad_bottom: srgb(0xf5, 0xf6, 0xf8, 1.0),
                    edge: srgb(0x16, 0x17, 0x1a, 0.20),
                    inset_top: srgb(0xff, 0xff, 0xff, 0.96),
                    inset_bottom: srgb(0x16, 0x17, 0x1a, 0.06),
                    shadow_far: srgb(0x16, 0x17, 0x1a, 0.14),
                    shadow_near: srgb(0x16, 0x17, 0x1a, 0.08),
                    ink: srgb(0x16, 0x17, 0x1a, 1.0),
                    muted: srgb(0x4d, 0x4f, 0x57, 1.0),
                    live: srgb(0xd9, 0x34, 0x2a, 1.0),
                    live_ring: srgb(0xd9, 0x34, 0x2a, 0.18),
                    level: srgb(0x1b, 0x9a, 0x4e, 1.0),
                    cloud: srgb(0xa8, 0x62, 0x00, 1.0),
                    cloud_ink: srgb(0x84, 0x4c, 0x00, 1.0),
                    meter_track: srgb(0xe4, 0xe6, 0xeb, 1.0),
                    meter_inset: srgb(0x16, 0x17, 0x1a, 0.12),
                    meter_sweep: srgb(0x16, 0x17, 0x1a, 0.48),
                    badge_top: srgb(0xec, 0xee, 0xf2, 1.0),
                    badge_bottom: srgb(0xec, 0xee, 0xf2, 1.0),
                    badge_border: srgb(0x16, 0x17, 0x1a, 0.09),
                    badge_highlight: srgb(0xff, 0xff, 0xff, 0.85),
                    cloud_fill: srgb(0xa8, 0x62, 0x00, 0.09),
                    cloud_border: srgb(0xa8, 0x62, 0x00, 0.42),
                }
            } else {
                Self {
                    grad_top: srgb(0x21, 0x22, 0x27, 1.0),
                    grad_bottom: srgb(0x14, 0x15, 0x18, 1.0),
                    edge: Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 0.18,
                    },
                    inset_top: Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 0.15,
                    },
                    inset_bottom: srgb(0x00, 0x00, 0x00, 0.48),
                    shadow_far: srgb(0x00, 0x00, 0x00, 0.42),
                    shadow_near: srgb(0x00, 0x00, 0x00, 0.28),
                    ink: srgb(0xec, 0xed, 0xef, 1.0),
                    muted: srgb(0xa8, 0xaa, 0xb1, 1.0),
                    live: srgb(0xf2, 0x46, 0x3a, 1.0),
                    live_ring: srgb(0xf2, 0x46, 0x3a, 0.26),
                    level: srgb(0x3c, 0xcb, 0x6b, 1.0),
                    cloud: srgb(0xf0, 0xa5, 0x31, 1.0),
                    cloud_ink: srgb(0xf4, 0xb4, 0x4d, 1.0),
                    meter_track: srgb(0x0d, 0x0e, 0x11, 1.0),
                    meter_inset: srgb(0x00, 0x00, 0x00, 0.70),
                    meter_sweep: srgb(0xec, 0xed, 0xef, 0.56),
                    badge_top: srgb(0x26, 0x28, 0x2e, 1.0),
                    badge_bottom: srgb(0x1e, 0x20, 0x25, 1.0),
                    badge_border: Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 0.09,
                    },
                    badge_highlight: Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 0.08,
                    },
                    cloud_fill: srgb(0xf0, 0xa5, 0x31, 0.11),
                    cloud_border: srgb(0xf0, 0xa5, 0x31, 0.46),
                }
            }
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
        light_theme: bool,
        show_app: bool,
        show_mode: bool,
        level: Live<f32>,
        peak_offset: Live<[f32; 2]>,
        peak_opacity: Live<f32>,
        peak_color: Live<Color>,
        sweep_offset: Live<[f32; 2]>,
    }

    fn pill_view(s: &PillModel, _: &mut Cx<PillModel>) -> El {
        let pal = PillPalette::for_theme(s.light_theme);
        let lamp = match s.phase {
            PillPhase::Done => icon(&ICON_CHECK, 16.0).color(pal.level),
            PillPhase::Warning => icon(&ICON_WARNING, 16.0).color(pal.ink),
            PillPhase::Listening => {
                let dot = el().key("lamp").size(10.0, 10.0).radius(5.0).fill(pal.live);
                if s.cloud {
                    el().key("lamp-cloud-ring")
                        .size(17.0, 17.0)
                        .radius(8.5)
                        .border(1.5, pal.cloud)
                        .center()
                        .child(dot)
                } else {
                    dot.box_shadow(Shadow {
                        spread: 3.0,
                        color: pal.live_ring,
                        ..Shadow::default()
                    })
                }
            }
            PillPhase::Processing => el().key("lamp").size(10.0, 10.0).radius(5.0).fill(pal.ink),
            PillPhase::Warming => el().key("lamp").size(10.0, 10.0).radius(5.0).fill(pal.muted),
        };

        let show_badges_phase = matches!(s.phase, PillPhase::Listening | PillPhase::Processing);
        let has_app = show_badges_phase && s.show_app && !s.target.is_empty();
        let has_mode = show_badges_phase && s.show_mode && !s.mode.is_empty();
        let has_cloud = show_badges_phase && s.cloud;
        let has_any_badge = has_app || has_mode || has_cloud;

        let mut content = row()
            .key("pill")
            .h(PILL_H)
            .radius(PILL_H / 2.0)
            .fill(pal.grad_top)
            .gradient(pal.grad_top, pal.grad_bottom)
            .border(1.5, pal.edge)
            .box_shadow(Shadow {
                y: 1.0,
                color: pal.inset_top,
                inset: true,
                ..Shadow::default()
            })
            .box_shadow(Shadow {
                y: -1.0,
                color: pal.inset_bottom,
                inset: true,
                ..Shadow::default()
            })
            .box_shadow(Shadow {
                y: 8.0,
                blur: 20.0,
                color: pal.shadow_far,
                ..Shadow::default()
            })
            .box_shadow(Shadow {
                y: 2.0,
                blur: 6.0,
                color: pal.shadow_near,
                ..Shadow::default()
            })
            .pl(16.0)
            .pr(if has_any_badge { 8.0 } else { 18.0 })
            .gap(10.0)
            .items_center()
            .child(lamp);

        if s.phase == PillPhase::Listening {
            let meter = el()
                .key("meter-track")
                .size(METER_W, 6.0)
                .radius(3.0)
                .fill(pal.meter_track)
                .box_shadow(Shadow {
                    y: 1.0,
                    blur: 1.5,
                    color: pal.meter_inset,
                    inset: true,
                    ..Shadow::default()
                })
                .child(
                    el().key("meter-fill")
                        .absolute(0.0, 0.0)
                        .size(METER_W, 6.0)
                        .radius(3.0)
                        .fill(pal.level)
                        .origin(0.0, 0.5)
                        .live_w_frac(&s.level),
                )
                .child(
                    el().key("meter-peak")
                        .absolute(0.0, 0.0)
                        .size(PEAK_W, 6.0)
                        .radius(1.0)
                        .box_shadow(Shadow {
                            x: -1.5,
                            color: pal.meter_track,
                            ..Shadow::default()
                        })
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
                .fill(pal.meter_track)
                .box_shadow(Shadow {
                    y: 1.0,
                    blur: 1.5,
                    color: pal.meter_inset,
                    inset: true,
                    ..Shadow::default()
                })
                .child(
                    el().key("meter-sweep")
                        .absolute(0.0, 0.0)
                        .size(SWEEP_W, 6.0)
                        .radius(3.0)
                        .fill(pal.meter_sweep)
                        .live_offset(&s.sweep_offset),
                );
            content = content.child(sweep);
        }

        content = content.child(
            text(s.status_text.clone())
                .font(TextStyle::new(13.5, 500.0))
                .color(pal.ink),
        );

        if has_any_badge {
            let mut badges = row().key("badges").gap(4.0).items_center();

            if has_app {
                badges = badges.child(
                    row()
                        .key("badge-app")
                        .h(28.0)
                        .radius(14.0)
                        .px(10.0)
                        .gap(5.0)
                        .items_center()
                        .fill(pal.badge_top)
                        .gradient(pal.badge_top, pal.badge_bottom)
                        .border(1.0, pal.badge_border)
                        .box_shadow(Shadow {
                            y: 1.0,
                            color: pal.badge_highlight,
                            inset: true,
                            ..Shadow::default()
                        })
                        .child(icon(&ICON_APP_WINDOW, 12.0).color(pal.muted))
                        .child(
                            text(s.target.clone())
                                .font(TextStyle::new(11.5, 500.0).mono())
                                .color(pal.ink),
                        ),
                );
            }

            if has_mode {
                badges = badges.child(
                    row()
                        .key("badge-mode")
                        .h(28.0)
                        .radius(14.0)
                        .px(10.0)
                        .gap(5.0)
                        .items_center()
                        .fill(pal.badge_top)
                        .gradient(pal.badge_top, pal.badge_bottom)
                        .border(1.0, pal.badge_border)
                        .box_shadow(Shadow {
                            y: 1.0,
                            color: pal.badge_highlight,
                            inset: true,
                            ..Shadow::default()
                        })
                        .child(icon(&ICON_MAGIC_WAND, 12.0).color(pal.muted))
                        .child(
                            text(s.mode.clone())
                                .font(TextStyle::new(11.5, 500.0).mono().tracking(0.69))
                                .color(pal.ink),
                        ),
                );
            }

            if has_cloud {
                badges = badges.child(
                    row()
                        .key("badge-cloud")
                        .h(28.0)
                        .radius(14.0)
                        .px(10.0)
                        .items_center()
                        .fill(pal.cloud_fill)
                        .border(1.0, pal.cloud_border)
                        .child(
                            text("Cloud")
                                .font(TextStyle::new(11.5, 500.0).mono())
                                .color(pal.cloud_ink),
                        ),
                );
            }

            content = content.child(badges);
        }

        col().w_full().h_full().center().child(content)
    }

    // The "what can I say" list. It has a window of its own, so the pill's window and drawing
    // are exactly as they were without it. The window is as large as the full list and fully
    // transparent around the box; the box sits against the side nearest the pill.
    //
    // Sizes are fixed whatever the list holds, so the box never changes size as the app in
    // front changes. Nothing scrolls: the window takes no input, like the pill's.
    const LIST_PAD: f32 = 24.0; // room for the drop shadow
    const LIST_GAP: f32 = 10.0; // between the pill and the box
    const SHORT_W: f32 = 386.0;
    const SHORT_ROW_H: f32 = 30.0;
    const SHORT_FOOT_H: f32 = 38.0;
    const SHORT_H: f32 = SHORT_ROWS as f32 * SHORT_ROW_H + 14.0 + 1.0 + SHORT_FOOT_H;
    const FULL_W: f32 = 560.0;
    const FULL_LINE_H: f32 = 28.0;
    const FULL_FOOT_H: f32 = 34.0;
    const FULL_H: f32 = FULL_COLUMN_LINES as f32 * FULL_LINE_H + 16.0 + 1.0 + FULL_FOOT_H;
    const LIST_WIN_W: f32 = FULL_W + 2.0 * LIST_PAD;
    const LIST_WIN_H: f32 = FULL_H + 2.0 * LIST_PAD;
    /// From the screen edge to the list's window: past the pill (which is centred in its own
    /// window) and the gap, less the list window's own padding.
    const LIST_MARGIN: f32 = (OVERLAY_H + PILL_H) / 2.0 + LIST_GAP - LIST_PAD;
    /// Longest spoken form and description drawn, in characters; the rest is cut with "…".
    /// Text is cut here, by count, so no row depends on how the window measures it.
    const SAY_CHARS: usize = 30;
    const DOES_CHARS: usize = 18;

    struct ListModel {
        panel: Option<CommandPanel>,
        light_theme: bool,
        /// The pill is at the top of the screen, so the list hangs below it.
        at_top: bool,
    }

    fn clip(text: &str, max: usize) -> String {
        if text.chars().count() <= max {
            return text.to_string();
        }
        let cut: String = text.chars().take(max.saturating_sub(1)).collect();
        format!("{}…", cut.trim_end())
    }

    /// What to say, drawn word by word: words in ink, values the speaker supplies in grey.
    fn say_el(command: &SpokenCommand, pal: &PillPalette) -> El {
        let mut line = row().gap(7.0).items_center();
        let mut used = 0usize;
        for part in &command.parts {
            let (shown, color, weight) = match part {
                SpokenPart::Word(w) => (w.clone(), pal.ink, 500.0),
                SpokenPart::Value(v) => (format!("<{v}>"), pal.muted, 400.0),
            };
            let len = shown.chars().count() + 1;
            if used + len > SAY_CHARS {
                line = line.child(text("…").font(TextStyle::new(13.0, 400.0).mono()).color(pal.muted));
                break;
            }
            used += len;
            line = line.child(text(shown).font(TextStyle::new(13.0, weight).mono()).color(color));
        }
        line
    }

    fn chip(label: &str, pal: &PillPalette) -> El {
        row()
            .h(22.0)
            .radius(11.0)
            .px(8.0)
            .items_center()
            .fill(pal.badge_top)
            .border(1.0, pal.badge_border)
            .child(text(label.to_string()).font(TextStyle::new(11.5, 500.0).mono()).color(pal.ink))
    }

    fn note(label: impl Into<String>, pal: &PillPalette) -> El {
        text(label.into()).font(TextStyle::new(12.0, 400.0)).color(pal.muted)
    }

    fn rule(pal: &PillPalette) -> El {
        el().w_full().h(1.0).fill(pal.badge_border)
    }

    fn list_box(w: f32, h: f32, pal: &PillPalette) -> El {
        col()
            .key("list")
            .size(w, h)
            .radius(16.0)
            .fill(pal.grad_bottom)
            .gradient(pal.grad_top, pal.grad_bottom)
            .border(1.5, pal.edge)
            .box_shadow(Shadow {
                y: 8.0,
                blur: 20.0,
                color: pal.shadow_far,
                ..Shadow::default()
            })
            .box_shadow(Shadow {
                y: 2.0,
                blur: 6.0,
                color: pal.shadow_near,
                ..Shadow::default()
            })
    }

    fn short_list(panel: &CommandPanel, pal: &PillPalette) -> El {
        let short = panel.list.short();
        let mut rows = col().w_full().h(SHORT_ROWS as f32 * SHORT_ROW_H + 14.0).px(6.0).pt(8.0);
        for command in &short.rows {
            rows = rows.child(
                row()
                    .w_full()
                    .h(SHORT_ROW_H)
                    .px(10.0)
                    .gap(12.0)
                    .items_center()
                    .child(say_el(command, pal))
                    .child(el().grow(1.0))
                    .child(note(clip(&command.does, DOES_CHARS), pal)),
            );
        }

        let mut foot = row().w_full().h(SHORT_FOOT_H).px(14.0).gap(6.0).items_center();
        if let Some(example) = &short.example {
            foot = foot.child(note("Anywhere:", pal)).child(chip(&clip(&example.words(), 16), pal));
        } else if !short.rows_are_for_app {
            foot = foot.child(note("These work in every app", pal));
        }
        foot = foot.child(el().grow(1.0));
        if short.others > 0 {
            let others = if short.others == 1 { "for 1 other".to_string() } else { format!("for {} others", short.others) };
            foot = foot.child(note("say", pal)).child(chip(MORE_WORD, pal)).child(note(others, pal));
        } else {
            foot = foot.child(note("let go to close", pal));
        }

        list_box(SHORT_W, SHORT_H, pal).child(rows).child(rule(pal)).child(foot)
    }

    fn full_list(panel: &CommandPanel, pal: &PillPalette) -> El {
        let [left, right] = panel.list.columns(FULL_COLUMN_LINES);
        let column = |lines: &[FullLine]| -> El {
            let mut column = col().w((FULL_W - 1.0) / 2.0 - 2.0).h_full().px(6.0).pt(8.0);
            for line in lines {
                let mut one = row().w_full().h(FULL_LINE_H).px(10.0).gap(8.0).items_center();
                one = match line {
                    FullLine::Heading { title, count } => one
                        .child(text(clip(title, 26)).font(TextStyle::new(12.5, 600.0)).color(pal.muted))
                        .child(el().grow(1.0))
                        .child(text(count.to_string()).font(TextStyle::new(11.0, 400.0).mono()).color(pal.muted)),
                    FullLine::Command(command) => one.child(say_el(command, pal)),
                    FullLine::Cut { hidden } => one.child(note(format!("and {hidden} more, listed in Settings"), pal)),
                };
                column = column.child(one);
            }
            column
        };
        let columns = row()
            .w_full()
            .h(FULL_COLUMN_LINES as f32 * FULL_LINE_H + 16.0)
            .child(column(&left))
            .child(el().w(1.0).h_full().fill(pal.badge_border))
            .child(column(&right));
        let foot = row()
            .w_full()
            .h(FULL_FOOT_H)
            .px(14.0)
            .items_center()
            .child(note("Hold the command key and say one", pal))
            .child(el().grow(1.0))
            .child(note("closes after your next command", pal));
        list_box(FULL_W, FULL_H, pal).child(columns).child(rule(pal)).child(foot)
    }

    fn list_view(s: &ListModel, _: &mut Cx<ListModel>) -> El {
        let pal = PillPalette::for_theme(s.light_theme);
        let root = col().w_full().h_full().padding(LIST_PAD).items_center();
        let root = if s.at_top { root } else { root.justify_end() };
        match &s.panel {
            Some(panel) if panel.full => root.child(full_list(panel, &pal)),
            Some(panel) => root.child(short_list(panel, &pal)),
            None => root,
        }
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
        /// The "what can I say" list, in a window of its own beside the pill.
        list: OverlayHandle<ListModel>,
        list_visible: AtomicBool,
        visible: AtomicBool,
        listening: Arc<AtomicBool>,
        /// Warming or writing: the ballistics thread moves the sweep only while this is set.
        busy: Arc<AtomicBool>,
        target_rms_bits: Arc<AtomicU32>,
        light_theme: Arc<AtomicBool>,
        show_app: AtomicBool,
        show_mode: AtomicBool,
        app_handle: AppHandle<Host>,
        /// `None` when the tray could not be created; the pill still works.
        tray: Option<Mutex<TrayLampState>>,
    }

    impl RunePillHud {
        pub fn update_hud_config(&self, cfg: &HudConfig) {
            let light = cfg.theme.eq_ignore_ascii_case("light");
            let show_app = cfg.show_app;
            let show_mode = cfg.show_mode;
            self.light_theme.store(light, Ordering::Relaxed);
            self.show_app.store(show_app, Ordering::Relaxed);
            self.show_mode.store(show_mode, Ordering::Relaxed);
            let edge = if cfg.position == "top" {
                ScreenEdge::Top
            } else {
                ScreenEdge::Bottom
            };
            self.overlay.place(edge, OVERLAY_MARGIN);
            self.overlay.update(move |s: &mut PillModel, _| {
                s.light_theme = light;
                s.show_app = show_app;
                s.show_mode = show_mode;
            });
            let at_top = cfg.position == "top";
            self.list.place(edge, LIST_MARGIN);
            self.list.update(move |s: &mut ListModel, _| {
                s.light_theme = light;
                s.at_top = at_top;
            });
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
        fn set_command_panel(&self, panel: Option<CommandPanel>) -> bool {
            match panel {
                Some(panel) => {
                    let light_theme = self.light_theme.load(Ordering::Relaxed);
                    self.list.update(move |s: &mut ListModel, _| {
                        s.panel = Some(panel);
                        s.light_theme = light_theme;
                    });
                    if !self.list_visible.swap(true, Ordering::Relaxed) {
                        self.list.fade_in(Duration::from_millis(160));
                    }
                    true
                }
                None => {
                    // The model keeps the last list, so the box does not empty while it fades.
                    if self.list_visible.swap(false, Ordering::Relaxed) {
                        self.list.fade_out(Duration::from_millis(120));
                    }
                    false
                }
            }
        }

        fn set_state(&self, state: HudState) {
            self.refresh_tray(|t| t.hud = TrayLamp::of(&state));
            self.busy.store(
                matches!(state, HudState::WarmingGpu | HudState::Processing { .. }),
                Ordering::Relaxed,
            );
            let light_theme = self.light_theme.load(Ordering::Relaxed);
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
                        s.light_theme = light_theme;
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
                            s.light_theme = light_theme;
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
                        s.light_theme = light_theme;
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
                        s.light_theme = light_theme;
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
                        s.light_theme = light_theme;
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
        let initial_light = hud_cfg.theme.eq_ignore_ascii_case("light");
        let initial_pal = PillPalette::for_theme(initial_light);
        let level = Live::new(0.0f32);
        let peak_offset = Live::new([0.0f32, 0.0f32]);
        let peak_opacity = Live::new(0.0f32);
        let peak_color = Live::new(initial_pal.level);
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
            margin: OVERLAY_MARGIN,
            align: Align::Center,
            ..OverlaySpec::new("vaak pill", (OVERLAY_W, OVERLAY_H), pill_view)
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
                light_theme: initial_light,
                show_app: hud_cfg.show_app,
                show_mode: hud_cfg.show_mode,
                level: level.clone(),
                peak_offset: peak_offset.clone(),
                peak_opacity: peak_opacity.clone(),
                peak_color: peak_color.clone(),
                sweep_offset: sweep_offset.clone(),
            },
        );

        let list_spec = OverlaySpec {
            edge,
            margin: LIST_MARGIN,
            align: Align::Center,
            ..OverlaySpec::new("vaak commands", (LIST_WIN_W, LIST_WIN_H), list_view)
        };
        let list = app.overlay(
            list_spec
                .options(OverlayOptions {
                    input: OverlayInput::None,
                    keys: KeyPolicy::None,
                    prewarm: true,
                    exclude_from_capture: false,
                    ..Default::default()
                })
                .renderer(RendererKind::Cpu),
            ListModel {
                panel: None,
                light_theme: initial_light,
                at_top: hud_cfg.position == "top",
            },
        );

        let app_handle = app.handle();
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
                    // Let the daemon loop handle TrayAction::Quit so SidecarManager drops and
                    // kills whisper-server / llama-server before rune_hud.quit() exits the UI loop.
                    tray_cb(TrayAction::Quit);
                }
                _ => {}
            },
            _ => {}
        })
        .ok();

        let listening = Arc::new(AtomicBool::new(false));
        let busy = Arc::new(AtomicBool::new(false));
        let target_rms_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let light_theme = Arc::new(AtomicBool::new(initial_light));

        // 60 Hz broadcast-meter ballistics thread (12 ms rise / 300 ms fall + 3 px peak held 0.7 s).
        let ballistics_listening = Arc::clone(&listening);
        let ballistics_rms = Arc::clone(&target_rms_bits);
        let ballistics_busy = Arc::clone(&busy);
        let ballistics_light = Arc::clone(&light_theme);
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
                let pal = PillPalette::for_theme(ballistics_light.load(Ordering::Relaxed));
                peak_color.set(if peak > 6.0 / 7.0 {
                    pal.ink
                } else {
                    pal.level
                });
            }
        });

        let hud = Arc::new(RunePillHud {
            overlay,
            list,
            list_visible: AtomicBool::new(false),
            visible: AtomicBool::new(false),
            listening,
            busy,
            target_rms_bits,
            light_theme,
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

#[cfg(any(windows, target_os = "linux"))]
pub use host::{run_rune_host, RunePillHud, TrayAction};
