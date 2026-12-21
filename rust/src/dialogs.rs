use crate::extract::PasswordAnswer;
use std::path::Path;

#[cfg(windows)]
use std::cell::RefCell;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

pub const BUILTIN_CODEPAGES: [(&str, &str); 5] = [
    ("简体中文（GBK）", "936"),
    ("繁体中文（Big5）", "950"),
    ("日文（Shift_JIS）", "932"),
    ("韩文（EUC-KR）", "949"),
    ("UTF-8", "65001"),
];

pub fn codepage_from_choice(choice: &str) -> Option<String> {
    let choice = choice.trim();
    if let Some((_, code)) = BUILTIN_CODEPAGES.iter().find(|(name, _)| *name == choice) {
        return Some(code.to_string());
    }
    let digits = choice.split_whitespace().next().unwrap_or("");
    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        Some(digits.to_string())
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn ask_password(_archive: &Path, _retry: bool) -> Option<PasswordAnswer> {
    None
}

#[cfg(not(windows))]
pub fn ask_codepage(_custom: &[String]) -> Option<String> {
    None
}

#[cfg(windows)]
thread_local! {
    static RESULT: RefCell<Option<(i32, String, bool)>> = const { RefCell::new(None) };
}

#[cfg(windows)]
const ID_EDIT: i32 = 101;
#[cfg(windows)]
const ID_SHOW: i32 = 102;
#[cfg(windows)]
const ID_SAVE: i32 = 103;
#[cfg(windows)]
const ID_COMBO: i32 = 104;

#[cfg(windows)]
pub fn ask_password(archive: &Path, retry: bool) -> Option<PasswordAnswer> {
    let name = archive
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let prompt = if retry {
        "密码不正确，请重新输入："
    } else {
        "密码库里的密码都不对，请输入密码："
    };
    let (button, text, _) = run_dialog("SmartZip 需要密码", 380, 216, |hwnd| {
        child(hwnd, "STATIC", &format!("文件：{name}"), 16, 14, 340, 20, 0, 0x5000_0000 | 0x8000);
        child(hwnd, "STATIC", prompt, 16, 42, 340, 20, 0, 0x5000_0000);
        child(hwnd, "EDIT", "", 16, 66, 340, 26, ID_EDIT, 0x5081_00A0 | 0x0001_0000);
        child(hwnd, "BUTTON", "显示密码", 16, 100, 120, 24, ID_SHOW, 0x5001_0003);
        child(hwnd, "BUTTON", "本次使用", 16, 136, 104, 30, 1, 0x5001_0001);
        child(hwnd, "BUTTON", "使用并保存", 128, 136, 112, 30, ID_SAVE, 0x5001_0000);
        child(hwnd, "BUTTON", "取消", 248, 136, 108, 30, 2, 0x5001_0000);
        unsafe {
            SetFocus(GetDlgItem(hwnd, ID_EDIT));
        }
    })?;
    if text.is_empty() || button == 2 {
        return None;
    }
    Some(PasswordAnswer {
        password: text,
        remember: button == ID_SAVE,
    })
}

#[cfg(windows)]
pub fn ask_codepage(custom: &[String]) -> Option<String> {
    let mut items: Vec<String> = BUILTIN_CODEPAGES.iter().map(|(n, _)| n.to_string()).collect();
    items.extend(custom.iter().cloned());
    let (button, text, _) = run_dialog("请选择或输入代码页", 360, 190, |hwnd| {
        child(
            hwnd,
            "STATIC",
            "文件名乱码时，选择压缩包创建时使用的编码：",
            16,
            14,
            320,
            20,
            0,
            0x5000_0000,
        );
        let combo = child(hwnd, "COMBOBOX", "", 16, 42, 320, 200, ID_COMBO, 0x5021_0042 | 0x0001_0000);
        for item in &items {
            let w = wide(item);
            unsafe {
                SendMessageW(combo, 0x0143, 0, w.as_ptr() as isize);
            }
        }
        unsafe {
            SendMessageW(combo, 0x014E, 0, 0);
        }
        child(
            hwnd,
            "STATIC",
            "也可以直接输入代码页数字，例如 1252",
            16,
            78,
            320,
            20,
            0,
            0x5000_0000,
        );
        child(hwnd, "BUTTON", "解压", 140, 108, 94, 30, 1, 0x5001_0001);
        child(hwnd, "BUTTON", "取消", 242, 108, 94, 30, 2, 0x5001_0000);
        unsafe {
            SetFocus(combo);
        }
    })?;
    if button != 1 {
        return None;
    }
    codepage_from_choice(&text)
}

#[cfg(windows)]
fn run_dialog(
    title: &str,
    width: i32,
    height: i32,
    build: impl FnOnce(isize),
) -> Option<(i32, String, bool)> {
    #[repr(C)]
    struct WNDCLASSW {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: isize,
        h_icon: isize,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }
    #[repr(C)]
    struct MSG {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    unsafe extern "system" fn proc(hwnd: isize, msg: u32, w: usize, l: isize) -> isize {
        match msg {
            0x0111 => {
                let id = (w & 0xFFFF) as i32;
                let code = ((w >> 16) & 0xFFFF) as u32;
                if code != 0 {
                    return 0;
                }
                if id == ID_SHOW {
                    let edit = GetDlgItem(hwnd, ID_EDIT);
                    let shown = SendMessageW(GetDlgItem(hwnd, ID_SHOW), 0x00F0, 0, 0) == 1;
                    SendMessageW(edit, 0x00CC, if shown { 0 } else { 0x25CF }, 0);
                    InvalidateRect(edit, std::ptr::null(), 1);
                    SetFocus(edit);
                    return 0;
                }
                if id == 1 || id == 2 || id == ID_SAVE {
                    let source = if GetDlgItem(hwnd, ID_EDIT) != 0 { ID_EDIT } else { ID_COMBO };
                    let text = read_text(GetDlgItem(hwnd, source));
                    RESULT.with(|r| *r.borrow_mut() = Some((id, text, true)));
                    DestroyWindow(hwnd);
                }
                0
            }
            0x0010 => {
                RESULT.with(|r| *r.borrow_mut() = Some((2, String::new(), true)));
                DestroyWindow(hwnd);
                0
            }
            0x0002 => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(class: *const WNDCLASSW) -> u16;
        fn GetMessageW(msg: *mut MSG, hwnd: isize, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const MSG) -> i32;
        fn DispatchMessageW(msg: *const MSG) -> isize;
        fn IsDialogMessageW(hwnd: isize, msg: *mut MSG) -> i32;
    }

    RESULT.with(|r| *r.borrow_mut() = None);
    let class_name = wide("SmartZipRustDialog");
    let title_w = wide(title);
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let class = WNDCLASSW {
            style: 0,
            lpfn_wnd_proc: Some(proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: instance,
            h_icon: LoadIconW(instance, 1),
            h_cursor: LoadCursorW(0, 32512),
            hbr_background: 16,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
        };
        RegisterClassW(&class);
        let w = sc(width);
        let h = sc(height);
        let x = (GetSystemMetrics(0) - w) / 2;
        let y = (GetSystemMetrics(1) - h) / 2;
        let hwnd = CreateWindowExW(
            0x0000_0008 | 0x0001_0000,
            class_name.as_ptr(),
            title_w.as_ptr(),
            0x00C8_0000,
            x,
            y,
            w,
            h,
            0,
            0,
            instance,
            0,
        );
        if hwnd == 0 {
            return None;
        }
        build(hwnd);
        ShowWindow(hwnd, 5);
        SetForegroundWindow(hwnd);
        let mut msg = MSG {
            hwnd: 0,
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
        };
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &mut msg) != 0 {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    RESULT.with(|r| r.borrow_mut().take())
}

#[cfg(windows)]
fn child(parent: isize, class: &str, text: &str, x: i32, y: i32, w: i32, h: i32, id: i32, style: u32) -> isize {
    let class_w = wide(class);
    let text_w = wide(text);
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            class_w.as_ptr(),
            text_w.as_ptr(),
            style,
            sc(x),
            sc(y),
            sc(w),
            sc(h),
            parent,
            id as isize,
            GetModuleHandleW(std::ptr::null()),
            0,
        );
        SendMessageW(hwnd, 0x0030, font() as usize, 0);
        hwnd
    }
}

#[cfg(windows)]
fn font() -> isize {
    use std::sync::atomic::{AtomicIsize, Ordering};
    static FONT: AtomicIsize = AtomicIsize::new(0);
    let existing = FONT.load(Ordering::Relaxed);
    if existing != 0 {
        return existing;
    }
    let face = wide("Microsoft YaHei UI");
    let f = unsafe { CreateFontW(-sc(14), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr()) };
    FONT.store(f, Ordering::Relaxed);
    f
}

#[cfg(windows)]
fn sc(v: i32) -> i32 {
    let dpi = unsafe { GetDpiForSystem() }.max(96) as i32;
    v * dpi / 96
}

#[cfg(windows)]
fn read_text(h: isize) -> String {
    unsafe {
        let len = SendMessageW(h, 0x000E, 0, 0) as usize;
        let mut buf = vec![0u16; len + 2];
        SendMessageW(h, 0x000D, buf.len(), buf.as_mut_ptr() as isize);
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text).encode_wide().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        param: isize,
    ) -> isize;
    fn DefWindowProcW(hwnd: isize, msg: u32, w: usize, l: isize) -> isize;
    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn PostQuitMessage(code: i32);
    fn DestroyWindow(hwnd: isize) -> i32;
    fn LoadCursorW(instance: isize, name: usize) -> isize;
    fn LoadIconW(instance: isize, name: usize) -> isize;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetDpiForSystem() -> u32;
    fn SendMessageW(hwnd: isize, msg: u32, w: usize, l: isize) -> isize;
    fn GetDlgItem(hwnd: isize, id: i32) -> isize;
    fn SetFocus(hwnd: isize) -> isize;
    fn InvalidateRect(hwnd: isize, rect: *const i32, erase: i32) -> i32;
}

#[cfg(windows)]
#[link(name = "gdi32")]
extern "system" {
    fn CreateFontW(
        h: i32,
        w: i32,
        esc: i32,
        orient: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out_prec: u32,
        clip_prec: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> isize;
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
}

#[cfg(windows)]
thread_local! {
    static WATCH: RefCell<Option<(crate::extract::Progress, std::sync::Arc<std::sync::atomic::AtomicBool>)>> =
        const { RefCell::new(None) };
}

#[cfg(windows)]
const ID_LABEL: i32 = 201;
#[cfg(windows)]
const ID_BAR: i32 = 202;
#[cfg(windows)]
const ID_PCT: i32 = 203;

/// Runs `work` on a worker thread while a small progress window with a cancel button is
/// shown on the calling thread.
#[cfg(windows)]
pub fn run_with_progress<T: Send + 'static>(
    progress: crate::extract::Progress,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    #[repr(C)]
    struct WNDCLASSW {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: isize,
        h_icon: isize,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }
    #[repr(C)]
    struct MSG {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(class: *const WNDCLASSW) -> u16;
        fn GetMessageW(msg: *mut MSG, hwnd: isize, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const MSG) -> i32;
        fn DispatchMessageW(msg: *const MSG) -> isize;
        fn IsDialogMessageW(hwnd: isize, msg: *mut MSG) -> i32;
        fn SetTimer(hwnd: isize, id: usize, ms: u32, func: isize) -> usize;
        fn SetWindowTextW(hwnd: isize, text: *const u16) -> i32;
        fn EnableWindow(hwnd: isize, enable: i32) -> i32;
    }
    #[repr(C)]
    struct ICC {
        size: u32,
        flags: u32,
    }
    #[link(name = "comctl32")]
    extern "system" {
        fn InitCommonControlsEx(icc: *const ICC) -> i32;
    }

    unsafe extern "system" fn proc(hwnd: isize, msg: u32, w: usize, l: isize) -> isize {
        match msg {
            0x0113 => {
                let state = WATCH.with(|s| s.borrow().clone());
                if let Some((p, done)) = state {
                    if done.load(Ordering::Relaxed) {
                        DestroyWindow(hwnd);
                        return 0;
                    }
                    let pct = p.percent.load(Ordering::Relaxed);
                    let label = p.label.lock().unwrap().clone();
                    let text = if p.cancel.load(Ordering::Relaxed) {
                        "正在取消...".to_string()
                    } else {
                        format!("正在解压 {label}")
                    };
                    let t = wide(&text);
                    SetWindowTextW(GetDlgItem(hwnd, ID_LABEL), t.as_ptr());
                    SendMessageW(GetDlgItem(hwnd, ID_BAR), 0x0402, pct as usize, 0);
                    let pt = wide(&format!("{pct}%"));
                    SetWindowTextW(GetDlgItem(hwnd, ID_PCT), pt.as_ptr());
                }
                0
            }
            0x0111 | 0x0010 => {
                let is_cancel = msg == 0x0010 || (w & 0xFFFF) as i32 == 2;
                if is_cancel {
                    if let Some((p, _)) = WATCH.with(|s| s.borrow().clone()) {
                        p.cancel.store(true, Ordering::Relaxed);
                    }
                    EnableWindow(GetDlgItem(hwnd, 2), 0);
                }
                0
            }
            0x0002 => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }

    let done = Arc::new(AtomicBool::new(false));
    let done_worker = done.clone();
    let handle = std::thread::spawn(move || {
        let out = work();
        done_worker.store(true, Ordering::Relaxed);
        out
    });
    WATCH.with(|s| *s.borrow_mut() = Some((progress, done.clone())));

    let class_name = wide("SmartZipRustProgress");
    let title = wide("SmartZip - 正在解压");
    unsafe {
        let icc = ICC { size: 8, flags: 0x20 };
        InitCommonControlsEx(&icc);
        let instance = GetModuleHandleW(std::ptr::null());
        let class = WNDCLASSW {
            style: 0,
            lpfn_wnd_proc: Some(proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: instance,
            h_icon: LoadIconW(instance, 1),
            h_cursor: LoadCursorW(0, 32512),
            hbr_background: 16,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
        };
        RegisterClassW(&class);
        let w = sc(420);
        let h = sc(168);
        let x = (GetSystemMetrics(0) - w) / 2;
        let y = (GetSystemMetrics(1) - h) / 2;
        let hwnd = CreateWindowExW(
            0x0001_0000,
            class_name.as_ptr(),
            title.as_ptr(),
            0x00C8_0000 | 0x0002_0000,
            x,
            y,
            w,
            h,
            0,
            0,
            instance,
            0,
        );
        if hwnd != 0 {
            child(hwnd, "STATIC", "正在准备...", 16, 14, 380, 20, ID_LABEL, 0x5000_0000 | 0x4000);
            child(hwnd, "msctls_progress32", "", 16, 44, 330, 20, ID_BAR, 0x5000_0001);
            child(hwnd, "STATIC", "0%", 352, 44, 44, 20, ID_PCT, 0x5000_0002);
            child(hwnd, "BUTTON", "取消", 302, 84, 94, 30, 2, 0x5001_0000);
            SetTimer(hwnd, 1, 150, 0);
            ShowWindow(hwnd, 5);
            let mut msg = MSG {
                hwnd: 0,
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt_x: 0,
                pt_y: 0,
            };
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                if IsDialogMessageW(hwnd, &mut msg) != 0 {
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    WATCH.with(|s| *s.borrow_mut() = None);
    handle.join().expect("extraction thread panicked")
}

#[cfg(not(windows))]
pub fn run_with_progress<T>(_progress: crate::extract::Progress, work: impl FnOnce() -> T) -> T {
    work()
}

/// Small topmost notice that disappears by itself, like the original SmartZip tooltip.
#[cfg(windows)]
pub fn toast(text: &str) {
    #[repr(C)]
    struct MSG {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetMessageW(msg: *mut MSG, hwnd: isize, min: u32, max: u32) -> i32;
        fn DispatchMessageW(msg: *const MSG) -> isize;
        fn SetTimer(hwnd: isize, id: usize, ms: u32, func: isize) -> usize;
        fn GetCursorPos(pt: *mut [i32; 2]) -> i32;
    }
    let class = wide("STATIC");
    let body = wide(&format!("  {text}  "));
    unsafe {
        let mut pt = [0i32; 2];
        GetCursorPos(&mut pt);
        let w = sc(16 + 14 * text.chars().count() as i32).max(sc(140));
        let h = sc(34);
        let hwnd = CreateWindowExW(
            0x0000_0008 | 0x0000_0080 | 0x0800_0000,
            class.as_ptr(),
            body.as_ptr(),
            0x9080_0201,
            pt[0] + sc(12),
            pt[1] + sc(16),
            w,
            h,
            0,
            0,
            GetModuleHandleW(std::ptr::null()),
            0,
        );
        if hwnd == 0 {
            return;
        }
        SendMessageW(hwnd, 0x0030, font() as usize, 1);
        ShowWindow(hwnd, 4);
        let timer = SetTimer(0, 0, 1800, 0);
        let mut msg = MSG {
            hwnd: 0,
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
        };
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if msg.message == 0x0113 && msg.w_param == timer {
                break;
            }
            DispatchMessageW(&msg);
        }
        DestroyWindow(hwnd);
    }
}

#[cfg(not(windows))]
pub fn toast(text: &str) {
    eprintln!("{text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codepage_choice_maps_names_and_numbers() {
        assert_eq!(codepage_from_choice("简体中文（GBK）"), Some("936".into()));
        assert_eq!(codepage_from_choice("UTF-8"), Some("65001".into()));
        assert_eq!(codepage_from_choice(" 1252 "), Some("1252".into()));
        assert_eq!(codepage_from_choice("乱写"), None);
    }
}
