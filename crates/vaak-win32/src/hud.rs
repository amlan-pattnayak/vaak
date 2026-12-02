//! Native Win32 non-focus-stealing floating pill HUD (`WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT`).
//! Renders a crisp dark pill at the bottom-center of the primary screen with a live mic-level meter,
//! target/mode badge, and processing/done/warning states — never steals focus from Notepad or WezTerm.

#[cfg(windows)]
use std::ffi::OsStr;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
#[cfg(windows)]
use std::sync::{Mutex, OnceLock};
#[cfg(windows)]
use std::thread;

#[cfg(windows)]
use vaak_core::ports::{HudOverlay, HudState};
#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateRoundRectRgn, CreateSolidBrush, DeleteObject, DrawTextW,
    Ellipse, EndPaint, FillRect, InvalidateRect, SelectObject, SetBkMode, SetTextColor,
    SetWindowRgn, CLEARTYPE_QUALITY, DT_LEFT, DT_SINGLELINE, DT_VCENTER, FW_SEMIBOLD,
    PAINTSTRUCT, TRANSPARENT,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetSystemMetrics,
    PostMessageW, RegisterClassW, ShowWindow, TranslateMessage, MSG, SM_CXSCREEN, SM_CYSCREEN,
    SW_HIDE, SW_SHOWNOACTIVATE, WM_APP, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

#[cfg(windows)]
const PILL_W: i32 = 340;
#[cfg(windows)]
const PILL_H: i32 = 44;
#[cfg(windows)]
const WM_VAAK_UPDATE: u32 = WM_APP + 1;

#[cfg(windows)]
static HUD_STATE: OnceLock<Mutex<HudState>> = OnceLock::new();

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(windows)]
const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

#[cfg(windows)]
unsafe extern "system" fn pill_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_VAAK_UPDATE => {
            let state = HUD_STATE
                .get()
                .and_then(|m| m.lock().ok())
                .map(|g| g.clone())
                .unwrap_or(HudState::Hidden);
            if matches!(state, HudState::Hidden) {
                let _ = ShowWindow(hwnd, SW_HIDE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                let _ = InvalidateRect(hwnd, None, true);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);

            // Background pill (#181A1D)
            let bg = CreateSolidBrush(rgb(24, 26, 29));
            let full = RECT {
                left: 0,
                top: 0,
                right: PILL_W,
                bottom: PILL_H,
            };
            FillRect(hdc, &full, bg);
            let _ = DeleteObject(bg);

            let state = HUD_STATE
                .get()
                .and_then(|m| m.lock().ok())
                .map(|g| g.clone())
                .unwrap_or(HudState::Hidden);

            let (dot_color, label, meter_rms) = match state {
                HudState::Hidden => (rgb(100, 100, 100), String::new(), None),
                HudState::WarmingGpu => (rgb(245, 158, 11), "vaak · Warming GPU...".to_string(), None),
                HudState::Listening {
                    target_badge,
                    mode_badge,
                    rms,
                    ..
                } => (
                    rgb(214, 59, 47),
                    format!("REC  {target_badge} · {mode_badge}"),
                    Some(rms),
                ),
                HudState::Processing {
                    target_badge,
                    mode_badge,
                    ..
                } => (
                    rgb(245, 158, 11),
                    format!("Transcribing · {target_badge} · {mode_badge}"),
                    None,
                ),
                HudState::Done { preview } => {
                    let short: String = preview.chars().take(34).collect();
                    (rgb(74, 222, 128), format!("OK  {short}"), None)
                }
                HudState::Warning { message } => (rgb(251, 146, 60), message, None),
            };

            // Status dot
            let dot_brush = CreateSolidBrush(dot_color);
            let old_brush = SelectObject(hdc, dot_brush);
            let _ = Ellipse(hdc, 16, 17, 26, 27);
            SelectObject(hdc, old_brush);
            let _ = DeleteObject(dot_brush);

            // Live mic volume meter bar when listening
            let text_left = if let Some(rms) = meter_rms {
                let bar_bg = CreateSolidBrush(rgb(52, 56, 62));
                let bg_rect = RECT {
                    left: 34,
                    top: 18,
                    right: 84,
                    bottom: 26,
                };
                FillRect(hdc, &bg_rect, bar_bg);
                let _ = DeleteObject(bar_bg);

                // Scale RMS (0.0..0.15) into 0..50 px
                let fill_w = ((rms * 600.0).clamp(0.0, 50.0)) as i32;
                if fill_w > 0 {
                    let bar_fg = CreateSolidBrush(rgb(74, 222, 128));
                    let fg_rect = RECT {
                        left: 34,
                        top: 18,
                        right: 34 + fill_w,
                        bottom: 26,
                    };
                    FillRect(hdc, &fg_rect, bar_fg);
                    let _ = DeleteObject(bar_fg);
                }
                94
            } else {
                34
            };

            // Label text
            let font_name = to_wide_null("Segoe UI");
            let font = CreateFontW(
                16,
                0,
                0,
                0,
                FW_SEMIBOLD.0 as i32,
                0,
                0,
                0,
                0,
                0,
                0,
                CLEARTYPE_QUALITY.0 as u32,
                0,
                PCWSTR(font_name.as_ptr()),
            );
            let old_font = SelectObject(hdc, font);
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, rgb(243, 241, 236));

            let mut text_rect = RECT {
                left: text_left,
                top: 0,
                right: PILL_W - 14,
                bottom: PILL_H,
            };
            let mut wlabel = to_wide_null(&label);
            let wlen = wlabel.len().saturating_sub(1);
            DrawTextW(
                hdc,
                &mut wlabel[..wlen],
                &mut text_rect,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );

            SelectObject(hdc, old_font);
            let _ = DeleteObject(font);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(windows)]
pub struct Win32PillHud {
    hwnd_raw: usize,
}

#[cfg(windows)]
impl Win32PillHud {
    pub fn spawn() -> Self {
        let _ = HUD_STATE.set(Mutex::new(HudState::Hidden));
        let (tx, rx) = crossbeam_channel::bounded::<usize>(1);

        thread::spawn(move || unsafe {
            let hinstance: HINSTANCE = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
            let class_name = to_wide_null("VaakFloatingPillClass");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(pill_wnd_proc),
                hInstance: hinstance,
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&wc);

            let screen_w = GetSystemMetrics(SM_CXSCREEN);
            let screen_h = GetSystemMetrics(SM_CYSCREEN);
            let x = (screen_w - PILL_W) / 2;
            let y = screen_h - PILL_H - 64;

            let title = to_wide_null("vaak");
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                x,
                y,
                PILL_W,
                PILL_H,
                HWND::default(),
                None,
                hinstance,
                None,
            )
            .unwrap_or_default();

            if !hwnd.0.is_null() {
                let rgn = CreateRoundRectRgn(0, 0, PILL_W + 1, PILL_H + 1, 22, 22);
                SetWindowRgn(hwnd, rgn, true);
            }

            let _ = tx.send(hwnd.0 as usize);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });

        let hwnd_raw = rx.recv().unwrap_or(0);
        Self { hwnd_raw }
    }
}

#[cfg(windows)]
impl HudOverlay for Win32PillHud {
    fn set_state(&self, state: HudState) {
        if let Some(m) = HUD_STATE.get() {
            if let Ok(mut guard) = m.lock() {
                *guard = state;
            }
        }
        if self.hwnd_raw != 0 {
            unsafe {
                let _ = PostMessageW(
                    HWND(self.hwnd_raw as *mut _),
                    WM_VAAK_UPDATE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}
