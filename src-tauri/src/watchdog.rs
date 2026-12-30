//! Same binary, different process. No dependence on WebView, Tauri or its message pump.
use std::{
    io::{BufRead, Write},
    process::{ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager};
use windows_sys::Win32::{
    Foundation::*,
    System::{Diagnostics::ToolHelp::*, Threading::*},
    UI::{
        Input::{KeyboardAndMouse::*, XboxController::*},
        WindowsAndMessaging::*,
    },
};

static PIPE: Mutex<Option<ChildStdin>> = Mutex::new(None);
static STOPPING: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
static COMBO: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0x320);

fn send(s: &str) {
    if let Ok(mut pipe) = PIPE.lock() {
        if let Some(p) = pipe.as_mut() {
            let _ = writeln!(p, "{s}");
        }
    }
}

#[tauri::command]
pub fn console_heartbeat() {
    send("beat")
}

#[tauri::command]
pub fn guard_ready() -> bool {
    READY.load(Ordering::Acquire)
}

#[tauri::command]
pub fn configure_combo(combo: String) -> Result<(), String> {
    let mask = match combo.as_str() {
        "shoulders-view" => 0x320,
        "sticks-menu" => 0xd0,
        "view-menu" => 0x30,
        "off" => 0,
        _ => return Err("Combinazione non supportata.".into()),
    };
    COMBO.store(mask, Ordering::Relaxed);
    Ok(())
}

pub fn stop() {
    STOPPING.store(true, Ordering::Release);
    send("exit");
}

fn own_parent(pid: u32) -> bool {
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if s == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut row = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(s, &mut row);
        let mut matched = false;
        while ok != 0 {
            if row.th32ProcessID == std::process::id() {
                matched = row.th32ParentProcessID == pid;
                break;
            }
            ok = Process32NextW(s, &mut row);
        }
        CloseHandle(s);
        matched
    }
}

fn recover(hwnd: usize, pid: u32) {
    unsafe {
        let mut owner = 0;
        GetWindowThreadProcessId(hwnd as HWND, &mut owner);
        if owner == pid {
            // SW_FORCEMINIMIZE works even if the UI thread has stopped dispatching.
            ShowWindow(hwnd as HWND, SW_FORCEMINIMIZE);
        }
    }
    if crate::system::nexus_shell() {
        let _ = crate::system::set_shell_mode(false);
        let _ = crate::system::launch_desktop();
    }
    let _ = crate::system::power_action("taskmgr");
}

fn down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key as i32) < 0 }
}

pub fn enter_if_guard() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--nexus-watchdog") {
        return false;
    }
    let Some(pid) = args.next().and_then(|v| v.parse::<u32>().ok()) else {
        return true;
    };
    if !own_parent(pid) {
        return true;
    }
    let parent = unsafe {
        OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        )
    };
    if parent.is_null() {
        return true;
    }
    let mut path = [0u16; 4096];
    let mut len = path.len() as u32;
    if unsafe { QueryFullProcessImageNameW(parent, 0, path.as_mut_ptr(), &mut len) } == 0
        || std::env::current_exe().ok().as_deref()
            != Some(std::path::Path::new(&String::from_utf16_lossy(
                &path[..len as usize],
            )))
    {
        unsafe { CloseHandle(parent) };
        return true;
    }
    let retry = args.next().as_deref() == Some("retry");
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut last = Instant::now();
    let (mut hwnd, mut previous, mut recovered) = (0usize, false, false);
    let mut clean = false;
    println!("guard-ready");
    let _ = std::io::stdout().flush();
    loop {
        while let Ok(msg) = rx.try_recv() {
            match msg.as_str() {
                "exit" => clean = true,
                "beat" => last = Instant::now(),
                _ => {
                    if let Some(id) = msg.strip_prefix("window:").and_then(|v| v.parse().ok()) {
                        if hwnd == 0 {
                            last = Instant::now();
                        }
                        hwnd = id;
                    }
                }
            }
        }
        if clean {
            break;
        }
        if unsafe { WaitForSingleObject(parent, 35) } == WAIT_OBJECT_0 {
            // A final message can still be in transit at process shutdown.
            for msg in rx
                .recv_timeout(Duration::from_millis(100))
                .into_iter()
                .chain(rx.try_iter())
            {
                if msg == "exit" {
                    clean = true;
                }
            }
            let mut code = 0;
            unsafe { GetExitCodeProcess(parent, &mut code) };
            if !clean && code != 0 && !recovered {
                let restarted = !retry
                    && std::env::current_exe()
                        .ok()
                        .is_some_and(|p| Command::new(p).arg("--recovered").spawn().is_ok());
                if !restarted {
                    recover(0, pid);
                }
            }
            break;
        }
        // F12 is reserved for debugging in RegisterHotKey. Read the chord directly.
        let chord = down(VK_CONTROL) && down(VK_MENU) && down(VK_F12);
        if (chord && !previous) || (!recovered && last.elapsed() > Duration::from_secs(60)) {
            recovered = true;
            recover(hwnd, pid);
            println!("emergency");
            let _ = std::io::stdout().flush();
        }
        previous = chord;
    }
    unsafe { CloseHandle(parent) };
    true
}

pub fn spawn_guard() {
    thread::spawn(|| {
        while !STOPPING.load(Ordering::Acquire) {
            let Ok(exe) = std::env::current_exe() else {
                return;
            };
            let mut cmd = Command::new(exe);
            cmd.arg("--nexus-watchdog")
                .arg(std::process::id().to_string());
            if std::env::args().any(|a| a == "--recovered") {
                cmd.arg("retry");
            }
            if let Ok(mut child) = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn() {
                *PIPE.lock().unwrap() = child.stdin.take();
                let input = std::io::BufReader::new(child.stdout.take().unwrap());
                for line in input.lines().map_while(Result::ok) {
                    if line == "guard-ready" {
                        READY.store(true, Ordering::Release);
                    }
                    if line == "emergency" {
                        crate::native_launchers::emergency();
                    }
                }
                let _ = child.wait();
            }
            READY.store(false, Ordering::Release);
            thread::sleep(Duration::from_secs(2));
        }
    });
}

pub fn start_controls(app: tauri::AppHandle, hwnd: usize) {
    let ping = app.clone();
    thread::spawn(move || {
        while !STOPPING.load(Ordering::Acquire) {
            send(&format!("window:{hwnd}"));
            if let Some(main) = ping.get_webview("main") {
                let _ = main.eval("window.dispatchEvent(new Event('nexus-ping'))");
            }
            thread::sleep(Duration::from_secs(3));
        }
    });
    thread::spawn(move || {
        let mut pressed = [None; 4];
        let mut fired = [false; 4];
        let mut key_prev = false;
        let mut b_prev = false;
        let mut popup_prev = false;
        while !STOPPING.load(Ordering::Acquire) {
            let key = down(VK_CONTROL) && down(VK_MENU) && down(b'N' as u16);
            let mut home = key && !key_prev;
            key_prev = key;
            let combo = COMBO.load(Ordering::Relaxed);
            let mut cancel = false;
            for i in 0..4 {
                let mut state = XINPUT_STATE::default();
                let connected = unsafe { XInputGetState(i as u32, &mut state) } == 0;
                let b = state.Gamepad.wButtons;
                cancel |= connected && b & XINPUT_GAMEPAD_B != 0;
                if connected && combo != 0 && b & combo == combo {
                    let start = pressed[i].get_or_insert_with(Instant::now);
                    if !fired[i] && start.elapsed() >= Duration::from_secs(2) {
                        home = true;
                        fired[i] = true;
                    }
                } else {
                    pressed[i] = None;
                    fired[i] = false;
                }
            }
            let back = cancel || down(VK_ESCAPE);
            if back
                && !popup_prev
                && crate::store_popup::is_open()
                && crate::native_launchers::console_focused()
            {
                crate::store_popup::back(&app);
            }
            popup_prev = back;
            if home {
                crate::native_launchers::home();
                let _ = app.emit_to(
                    "main",
                    if key { "console-home" } else { "console-quick" },
                    (),
                );
            } else if cancel && !b_prev && crate::native_launchers::waiting() {
                let _ = app.emit_to("main", "console-cancel", ());
            }
            b_prev = cancel;
            thread::sleep(Duration::from_millis(40));
        }
    });
}
