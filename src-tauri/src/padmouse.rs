//! Il cursore XInput è attivo solo in Nexus.
#[cfg(windows)]
pub fn start(app: tauri::AppHandle) {
    use tauri::Manager;
    #[repr(C)]
    #[derive(Default)]
    struct State {
        packet: u32,
        buttons: u16,
        lt: u8,
        rt: u8,
        lx: i16,
        ly: i16,
        rx: i16,
        ry: i16,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[link(name = "xinput1_4")]
    extern "system" {
        fn XInputGetState(user: u32, state: *mut State) -> u32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(p: *mut Point) -> i32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn mouse_event(flags: u32, dx: u32, dy: u32, data: i32, extra: usize);
    }
    const STICKS: u16 = 0x0040 | 0x0080;
    const A: u16 = 0x1000;

    std::thread::spawn(move || {
        let (mut active, mut prev, mut mouse_down) = (false, 0u16, false);
        loop {
            std::thread::sleep(std::time::Duration::from_millis(12));
            let mut s = State::default();
            if !(0..4).any(|i| unsafe { XInputGetState(i, &mut s) } == 0) {
                if mouse_down {
                    unsafe { mouse_event(0x0004, 0, 0, 0, 0) };
                    mouse_down = false;
                }
                if active {
                    active = false;
                    if let Some(w) = app.get_webview("main") {
                        let _ = w.eval(
                            "window.__cursor=false; document.body?.classList.remove('cursor-on')",
                        );
                    }
                }
                prev = 0;
                std::thread::sleep(std::time::Duration::from_secs(1));
                continue;
            }
            let b = s.buttons;
            if !crate::native_launchers::console_focused() {
                if mouse_down {
                    unsafe { mouse_event(0x0004, 0, 0, 0, 0) };
                    mouse_down = false;
                }
                if active {
                    active = false;
                    if let Some(w) = app.get_webview("main") {
                        let _=w.eval("window.__cursor=false; document.body?.classList.remove(\x27cursor-on\x27)");
                    }
                }
                prev = b;
                continue;
            }
            if b == STICKS && prev & STICKS != STICKS {
                active = !active;
                if let Some(w) = app.get_webview("main") {
                    let _ = w.eval(&format!("window.__cursor={active};document.body?.classList.toggle('cursor-on',{active})"));
                }
                if !active && mouse_down {
                    unsafe { mouse_event(0x0004, 0, 0, 0, 0) };
                    mouse_down = false;
                }
            }
            if active {
                // zona morta e accelerazione: piccoli movimenti precisi
                let axis = |v: i16| {
                    let n = v as f32 / 32767.0;
                    if n.abs() < 0.2 {
                        0.0
                    } else {
                        n * n.abs()
                    }
                };
                let (dx, dy) = (axis(s.lx) * 22.0, -axis(s.ly) * 22.0);
                unsafe {
                    let mut p = Point::default();
                    if (dx != 0.0 || dy != 0.0) && GetCursorPos(&mut p) != 0 {
                        SetCursorPos(p.x + dx.round() as i32, p.y + dy.round() as i32);
                    }
                    if b & A != 0 && prev & A == 0 {
                        mouse_event(0x0002, 0, 0, 0, 0);
                        mouse_down = true;
                    }
                    if b & A == 0 && mouse_down {
                        mouse_event(0x0004, 0, 0, 0, 0);
                        mouse_down = false;
                    }
                    let wheel = (axis(s.ry) * 40.0) as i32;
                    if wheel != 0 {
                        mouse_event(0x0800, 0, 0, wheel, 0);
                    }
                }
            }
            prev = b;
        }
    });
}

#[cfg(not(windows))]
pub fn start(_app: tauri::AppHandle) {}
