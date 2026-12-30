#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
mod fixture {
    // Two real top-level Win32 test windows. Protocol frames come from the external test driver.
    #![allow(unsafe_op_in_unsafe_fn)]
    use std::{
        mem::zeroed,
        process::Command,
        ptr::{null, null_mut},
    };
    use windows_sys::{
        Win32::{
            Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::*,
        },
        core::w,
    };
    unsafe fn line(dc: HDC, x: i32, y: i32, c: u32, s: &str) {
        SetTextColor(dc, c);
        let t: Vec<u16> = s.encode_utf16().collect();
        TextOutW(dc, x, y, t.as_ptr(), t.len() as i32);
    }
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m {
            WM_LBUTTONDOWN => {
                SetWindowLongPtrW(h, GWLP_USERDATA, GetWindowLongPtrW(h, GWLP_USERDATA) + 1);
                InvalidateRect(h, null(), 1);
                0
            }
            WM_PAINT => {
                let mut ps = zeroed();
                let dc = BeginPaint(h, &mut ps);
                let mut r = zeroed();
                GetClientRect(h, &mut r);
                let b = CreateSolidBrush(0x271b11);
                FillRect(dc, &r, b);
                DeleteObject(b);
                SetBkMode(dc, 1);
                let mut name = [0; 48];
                let n = GetWindowTextW(h, name.as_mut_ptr(), 48);
                let name = String::from_utf16_lossy(&name[..n as usize]);
                let font = CreateFontW(-17, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, w!("Consolas"));
                let old = SelectObject(dc, font);
                line(
                    dc,
                    22,
                    22,
                    0xdee5ac,
                    "WIN32 TEST WINDOW    /    SSH Glass Monitor",
                );
                line(
                    dc,
                    22,
                    58,
                    0xbce765,
                    &format!(
                        "SSH: {name}       clicks received: {}",
                        GetWindowLongPtrW(h, GWLP_USERDATA)
                    ),
                );
                for j in 0..16 {
                    line(
                        dc,
                        22,
                        105 + j * 24,
                        0x907866,
                        &format!(
                            "test row {:02}    |   terminal content behind the overlay   |   {}",
                            j + 1,
                            name
                        ),
                    );
                }
                SelectObject(dc, old);
                DeleteObject(font);
                EndPaint(h, &ps);
                0
            }
            WM_APP => {
                SetWindowPos(h, null_mut(), w as i32, l as i32, 620, 495, SWP_NOZORDER);
                0
            }
            x if x == WM_APP + 1 => {
                SetWindowTextW(h, if w == 0 { w!("alpha") } else { w!("beta") });
                InvalidateRect(h, null(), 1);
                0
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }
    pub fn main() {
        unsafe {
            let module = GetModuleHandleW(null());
            let class = w!("GlassFixture");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: module,
                lpszClassName: class,
                ..zeroed()
            });
            let make = |title, x| {
                CreateWindowExW(
                    0,
                    class,
                    title,
                    WS_VISIBLE | WS_OVERLAPPEDWINDOW,
                    x,
                    95,
                    650,
                    545,
                    null_mut(),
                    null_mut(),
                    module,
                    null(),
                )
            };
            let a = make(w!("alpha"), 32);
            let mut b = make(w!("beta"), 740);
            assert!(!a.is_null() && !b.is_null());
            let mut plugin = Command::new("bin/oxide-hud.exe").spawn().unwrap();
            loop {
                let mut msg = zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if plugin.try_wait().unwrap().is_some() {
                    break;
                }
                if let Ok(op) = std::fs::read_to_string("action.txt") {
                    let _ = std::fs::remove_file("action.txt");
                    match op.trim() {
                        // Moving a tab out and back creates and destroys the
                        // second owner HWND without ending its SSH terminal.
                        "merge" if !b.is_null() => {
                            DestroyWindow(b);
                            b = null_mut();
                        }
                        "detach" if b.is_null() => {
                            b = make(w!("alpha"), 740);
                            assert!(!b.is_null());
                        }
                        "alpha" => {
                            SendMessageW(b, WM_APP + 1, 0, 0);
                        }
                        "beta" => {
                            SendMessageW(b, WM_APP + 1, 1, 0);
                        }
                        "split-alpha" => {
                            SetWindowTextW(b, w!("alpha (2)"));
                            InvalidateRect(b, null(), 1);
                        }
                        "move" => {
                            SendMessageW(a, WM_APP, 96, 300);
                        }
                        "same" => {
                            SendMessageW(a, WM_APP + 1, 1, 0);
                        }
                        "back" => {
                            SendMessageW(a, WM_APP + 1, 0, 0);
                        }
                        "away" => {
                            SetWindowTextW(b, w!("Settings"));
                        }
                        "preview" => {
                            SetWindowTextW(b, w!("SSH Glass Settings"));
                            InvalidateRect(b, null(), 1);
                        }
                        "return" => {
                            SetWindowTextW(b, w!("beta"));
                        }
                        "split" => {
                            SetWindowTextW(b, w!("beta (2)"));
                        }
                        "split-three" => {
                            SetWindowTextW(b, w!("beta (3)"));
                        }
                        "hide-hud" => {
                            // Simulate a hidden owned popup without destroying it.
                            let mut hud = null_mut();
                            loop {
                                hud = FindWindowExW(
                                    null_mut(),
                                    hud,
                                    w!("OxideGlassV1"),
                                    w!("SSH Glass"),
                                );
                                if hud.is_null() {
                                    break;
                                }
                                if GetWindow(hud, GW_OWNER) == b {
                                    ShowWindowAsync(hud, SW_HIDE);
                                    break;
                                }
                            }
                        }
                        "hide" => {
                            ShowWindow(b, SW_MINIMIZE);
                        }
                        "show" => {
                            ShowWindow(b, SW_RESTORE);
                        }
                        _ => {}
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }
}
#[cfg(windows)]
fn main() {
    fixture::main()
}
