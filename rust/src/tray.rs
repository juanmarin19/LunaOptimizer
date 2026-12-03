//! Icono en la bandeja del sistema (bandeja de Windows 11), menu contextual y
//! arranque en segundo plano.

use crate::win::*;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::OnceLock;

pub static SHOW: AtomicBool = AtomicBool::new(false);
pub static BOOST: AtomicBool = AtomicBool::new(false);
pub static QUIT: AtomicBool = AtomicBool::new(false);

static CTX: OnceLock<egui::Context> = OnceLock::new();
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static TRAY_ICON: AtomicIsize = AtomicIsize::new(0);

const WM_TRAY: u32 = WM_APP + 1;

fn repaint() {
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

/// true si esta instancia es la primera (mutex por sesion de Windows).
pub fn single_instance() -> bool {
    unsafe {
        let name = wide("Local\\LunaOptimizerSingleInstance");
        let h = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
        if h == 0 {
            return true;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            false
        } else {
            // El handle queda vivo durante todo el proceso a proposito.
            true
        }
    }
}

/// Despierta a la instancia que ya esta corriendo.
pub fn signal_show() {
    unsafe {
        let ev = CreateEventW(std::ptr::null(), 0, 0, wide("Local\\LunaOptimizerShow").as_ptr());
        if ev != 0 {
            SetEvent(ev);
        }
    }
}

pub fn spawn(ctx: egui::Context) {
    let _ = CTX.set(ctx);
    std::thread::spawn(run);
}

fn run() {
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("LunaTrayWindowClass");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: icon_handle(),
            hCursor: 0,
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: 0,
        };
        RegisterClassExW(&wc);
        let title = wide("LunaOptimizerTray");
        let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), 0, 0, 0, 0, 0, 0, 0, hinst, std::ptr::null_mut());
        if hwnd == 0 {
            crate::core::log(&format!("tray: CreateWindowExW fallo err={}", GetLastError()));
            return;
        }
        TRAY_HWND.store(hwnd, Ordering::Relaxed);
        add_icon(hwnd);

        // Escucha de "otra instancia quiere abrir la ventana".
        std::thread::spawn(|| {
            unsafe {
                let ev = CreateEventW(std::ptr::null(), 0, 0, wide("Local\\LunaOptimizerShow").as_ptr());
                if ev == 0 {
                    return;
                }
                loop {
                    if WaitForSingleObject(ev, 500) == WAIT_OBJECT_0 {
                        SHOW.store(true, Ordering::Relaxed);
                        repaint();
                    }
                }
            }
        });

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn icon_handle() -> HICON {
    let cur = TRAY_ICON.load(Ordering::Relaxed);
    if cur != 0 {
        return cur;
    }
    let data: &[u8] = include_bytes!("../assets/LunaOptimizer.ico");
    let mut best: Option<(u32, usize, u32)> = None;
    if data.len() > 6 {
        let count = u16::from_le_bytes([data[4], data[5]]) as usize;
        for i in 0..count {
            let off = 6 + i * 16;
            if off + 16 > data.len() {
                break;
            }
            let dim = if data[off] == 0 { 256 } else { data[off] as u32 };
            let bytes = u32::from_le_bytes([data[off + 8], data[off + 9], data[off + 10], data[off + 11]]) as usize;
            let img = u32::from_le_bytes([data[off + 12], data[off + 13], data[off + 14], data[off + 15]]) as usize;
            if img + bytes > data.len() {
                continue;
            }
            let better = match best {
                None => true,
                Some((bd, _, _)) => {
                    // Preferir 32px; si no, el mayor por debajo de 64.
                    let score = |d: u32| if d == 32 { 0 } else if d == 48 { 1 } else if d == 64 { 2 } else { 3 };
                    (score(dim), std::cmp::Reverse(dim)) < (score(bd), std::cmp::Reverse(bd))
                }
            };
            if better {
                best = Some((dim, img, bytes as u32));
            }
        }
    }
    let mut h: HICON = 0;
    unsafe {
        if let Some((dim, off, size)) = best {
            h = CreateIconFromResourceEx(data.as_ptr().add(off), size, 1, 0x0003_0000, dim as i32, dim as i32, 0);
        }
        if h == 0 {
            h = LoadImageW(0, 32512isize as *const u16, IMAGE_ICON, 32, 32, 0);
        }
    }
    TRAY_ICON.store(h, Ordering::Relaxed);
    h
}

fn notify_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = icon_handle();
    let tip: Vec<u16> = "LunaOptimizer · optimizador de PC".encode_utf16().collect();
    let n = tip.len().min(127);
    nid.szTip[..n].copy_from_slice(&tip[..n]);
    nid
}

fn add_icon(hwnd: HWND) {
    let mut nid = notify_data(hwnd);
    let size = nid.cbSize;
    let icon = nid.hIcon;
    unsafe {
        let ok = Shell_NotifyIconW(NIM_ADD, &mut nid);
        crate::core::log(&format!(
            "tray add: hwnd={} icon={} cbSize={} ok={} err={}",
            hwnd,
            icon,
            size,
            ok,
            GetLastError()
        ));
        if ok != 0 {
            nid.uTimeoutOrVersion = 4;
            Shell_NotifyIconW(NIM_MODIFY, &mut nid);
        }
    }
}

pub fn remove_icon() {
    let hwnd = TRAY_HWND.load(Ordering::Relaxed);
    if hwnd != 0 {
        let mut nid = notify_data(hwnd);
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &mut nid);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let taskbar_created = {
        static ID: OnceLock<u32> = OnceLock::new();
        *ID.get_or_init(|| RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()))
    };
    match msg {
        WM_TRAY => {
            match (lp as u32) & 0xFFFF {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    SHOW.store(true, Ordering::Relaxed);
                    repaint();
                }
                WM_RBUTTONUP => show_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            match (wp & 0xFFFF) as u32 {
                1 => {
                    SHOW.store(true, Ordering::Relaxed);
                    repaint();
                }
                2 => {
                    BOOST.store(true, Ordering::Relaxed);
                    repaint();
                }
                3 => {
                    QUIT.store(true, Ordering::Relaxed);
                    repaint();
                }
                _ => {}
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => {
            if msg == taskbar_created {
                add_icon(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

fn show_menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu == 0 {
            return;
        }
        AppendMenuW(menu, MF_STRING, 1, wide("Abrir LunaOptimizer").as_ptr());
        AppendMenuW(menu, MF_STRING, 2, wide("Mejorar ahora").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, 3, wide("Salir").as_ptr());
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_LEFTALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        match cmd {
            1 => {
                SHOW.store(true, Ordering::Relaxed);
                repaint();
            }
            2 => {
                BOOST.store(true, Ordering::Relaxed);
                repaint();
            }
            3 => {
                QUIT.store(true, Ordering::Relaxed);
                repaint();
            }
            _ => {}
        }
    }
}

/// Redondeo y color de borde de Windows 11 + icono en la barra de tareas.
pub fn window_cosmetics() {
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(400));
        unsafe {
            let title = wide("LunaOptimizer");
            let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
            if hwnd == 0 {
                return;
            }
            let corner: u32 = 2; // DWMWCP_ROUND
            DwmSetWindowAttribute(hwnd, 33, &corner as *const u32 as *const c_void, 4);
            let dark: u32 = 1;
            DwmSetWindowAttribute(hwnd, 20, &dark as *const u32 as *const c_void, 4);
            let ico = icon_handle();
            SendMessageW(hwnd, 0x0080, 1, ico); // WM_SETICON, ICON_BIG
            SendMessageW(hwnd, 0x0080, 0, ico); // ICON_SMALL
        }
    });
}
