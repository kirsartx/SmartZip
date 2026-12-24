use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

pub fn no_gui() -> bool {
    std::env::var("SMARTZIP_NO_GUI").ok().as_deref() == Some("1")
}

pub fn system_uses_dark() -> bool {
    use std::sync::atomic::{AtomicI8, Ordering};
    static CACHED: AtomicI8 = AtomicI8::new(-1);
    let cached = CACHED.load(Ordering::Relaxed);
    if cached >= 0 {
        return cached == 1;
    }
    let dark = hkcu_dword(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    ) == Some(0);
    CACHED.store(if dark { 1 } else { 0 }, Ordering::Relaxed);
    dark
}

fn hide_console(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

#[cfg(windows)]
fn wide_z(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(windows)]
fn hkcu_dword(subkey: &str, name: &str) -> Option<u32> {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            key: isize,
            subkey: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut u8,
            size: *mut u32,
        ) -> i32;
    }
    let sub = wide_z(subkey);
    let value = wide_z(name);
    let mut data = 0u32;
    let mut size = 4u32;
    let rc = unsafe {
        RegGetValueW(
            0x8000_0001u32 as isize,
            sub.as_ptr(),
            value.as_ptr(),
            0x0000_0010,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut u8,
            &mut size,
        )
    };
    (rc == 0).then_some(data)
}

#[cfg(windows)]
fn hkcu_key_exists(path: &str) -> bool {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(key: isize, subkey: *const u16, options: u32, access: u32, out: *mut isize) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }
    let sub = path
        .strip_prefix(r"HKCU\")
        .or_else(|| path.strip_prefix(r"hkcu\"))
        .unwrap_or(path);
    let sub_w = wide_z(sub);
    let mut handle = 0isize;
    let rc = unsafe { RegOpenKeyExW(0x8000_0001u32 as isize, sub_w.as_ptr(), 0, 0x20019, &mut handle) };
    if rc == 0 {
        unsafe {
            RegCloseKey(handle);
        }
        true
    } else {
        false
    }
}

pub fn available_bytes(dir: &Path) -> std::io::Result<u64> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(
                dir: *const u16,
                avail: *mut u64,
                total: *mut u64,
                free: *mut u64,
            ) -> i32;
        }
        let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
        wide.push(0);
        let mut avail = 0u64;
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, std::ptr::null_mut(), std::ptr::null_mut()) };
        if ok == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(avail)
        }
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        Ok(u64::MAX)
    }
}

pub fn has_enough_space(free: u64, needed: u64) -> bool {
    needed == 0 || free >= needed
}

pub fn resolve_icon_path(app_dir: &Path, icon: &str) -> Option<PathBuf> {
    let raw = icon.trim();
    if raw.is_empty() {
        return None;
    }
    let expanded = raw.replace("%SmartZipDir%", &app_dir.display().to_string());
    let path = PathBuf::from(&expanded);
    let path = if path.is_absolute() {
        path
    } else {
        app_dir.join(path)
    };
    path.is_file().then_some(path)
}

pub fn recycle(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        recycle_windows(path)
    }
    #[cfg(not(windows))]
    {
        if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    }
}

pub fn reveal_args(path: &Path) -> Vec<String> {
    let raw = path.display().to_string();
    let clean = raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string();
    if path.is_file() {
        vec![format!("/select,{clean}")]
    } else {
        vec![clean]
    }
}

pub fn open_path(path: &Path) {
    if no_gui() {
        return;
    }
    let mut cmd = Command::new("explorer.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        for arg in reveal_args(path) {
            match arg.strip_prefix("/select,") {
                Some(target) => cmd.raw_arg(format!("/select,\"{target}\"")),
                None => cmd.raw_arg(format!("\"{arg}\"")),
            };
        }
    }
    #[cfg(not(windows))]
    cmd.args(reveal_args(path));
    let _ = cmd.spawn();
}

pub fn message(text: &str) {
    if no_gui() {
        eprintln!("{text}");
        return;
    }
    #[cfg(windows)]
    {
        message_box(text);
    }
    #[cfg(not(windows))]
    eprintln!("{text}");
}

pub fn register_context_menu(app_dir: &Path, enable: bool) -> Result<(), String> {
    register_context_menu_flags(app_dir, enable, enable, enable, enable)
}

pub fn register_context_menu_flags(
    app_dir: &Path,
    open: bool,
    unzip: bool,
    add: bool,
    unzip_cp: bool,
) -> Result<(), String> {
    let menu = app_dir.join("Contextmenu.exe");
    if (open || unzip || add || unzip_cp) && !menu.is_file() {
        return Err("Contextmenu.exe 不存在".into());
    }
    let cfg = crate::ini::load_config(app_dir);
    let icon = resolve_icon_path(app_dir, &cfg.icon);
    let items = [
        (
            r"HKCU\SOFTWARE\Classes\AllFilesystemObjects\shell\OpenZip",
            cfg.open_name.as_str(),
            "o",
            open,
        ),
        (r"HKCU\SOFTWARE\Classes\*\shell\UnZip", cfg.unzip_name.as_str(), "x", unzip),
        (
            r"HKCU\SOFTWARE\Classes\AllFilesystemObjects\shell\AddZip",
            cfg.add_name.as_str(),
            "a",
            add,
        ),
        (
            r"HKCU\SOFTWARE\Classes\*\shell\unZipCP",
            cfg.unzip_cp_name.as_str(),
            "xc",
            unzip_cp,
        ),
    ];
    for (key, title, action, enable) in items {
        if enable {
            let cmd = format!("\"{}\" {action} \"%1\"", menu.display());
            let title = if title.trim().is_empty() { "SmartZip" } else { title };
            reg_add(key, None, title)?;
            if let Some(icon) = &icon {
                reg_add(key, Some("Icon"), &icon.display().to_string())?;
            }
            reg_add(&format!("{key}\\command"), None, &cmd)?;
        } else {
            let mut cmd = Command::new("reg");
            hide_console(&mut cmd);
            let _ = cmd.args(["delete", key, "/f"]).status();
        }
    }
    Ok(())
}

pub fn context_menu_registered(key: &str) -> bool {
    #[cfg(windows)]
    {
        hkcu_key_exists(key)
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        false
    }
}

pub fn register_sendto(app_dir: &Path, enable: bool) -> Result<(), String> {
    register_sendto_flags(app_dir, enable, enable, enable, enable)
}

pub fn register_sendto_flags(
    app_dir: &Path,
    open: bool,
    unzip: bool,
    add: bool,
    unzip_cp: bool,
) -> Result<(), String> {
    let sendto = dirs_sendto()?;
    let exe = app_dir.join("SmartZip.exe");
    let cfg = crate::ini::load_config(app_dir);
    let items = [
        (cfg.open_name.as_str(), "用7-Zip打开", "o", open),
        (cfg.unzip_name.as_str(), "智能解压", "x", unzip),
        (cfg.add_name.as_str(), "压缩", "a", add),
        (cfg.unzip_cp_name.as_str(), "手动指定代码页解压", "xc", unzip_cp),
    ];
    for (name, fallback, action, enable) in items {
        let title = if name.trim().is_empty() { fallback } else { name };
        let lnk = sendto.join(format!("{title}.lnk"));
        let legacy = sendto.join(format!("{fallback}.lnk"));
        if enable {
            create_shortcut(&lnk, &exe, action)?;
            if legacy != lnk {
                let _ = fs::remove_file(legacy);
            }
        } else {
            let _ = fs::remove_file(lnk);
            let _ = fs::remove_file(legacy);
        }
    }
    Ok(())
}

pub fn sendto_registered(name: &str) -> bool {
    dirs_sendto()
        .map(|dir| dir.join(name).is_file())
        .unwrap_or(false)
}

fn dirs_sendto() -> Result<PathBuf, String> {
    let appdata = std::env::var("APPDATA").map_err(|e| e.to_string())?;
    Ok(PathBuf::from(appdata).join(r"Microsoft\Windows\SendTo"))
}

fn create_shortcut(lnk: &Path, target: &Path, args: &str) -> Result<(), String> {
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.Arguments='{}';$s.WorkingDirectory='{}';$s.Save()",
        lnk.display(),
        target.display(),
        args,
        target.parent().unwrap_or(Path::new(".")).display()
    );
    let mut cmd = Command::new("powershell");
    hide_console(&mut cmd);
    let status = cmd
        .args(["-NoProfile", "-Command", &script])
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("创建发送到快捷方式失败".into())
    }
}

fn reg_add(key: &str, value: Option<&str>, data: &str) -> Result<(), String> {
    let mut cmd = Command::new("reg");
    hide_console(&mut cmd);
    cmd.args(["add", key, "/f", "/t", "REG_SZ", "/d", data]);
    if let Some(v) = value {
        cmd.args(["/v", v]);
    } else {
        cmd.args(["/ve"]);
    }
    let status = cmd.status().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("写注册表失败: {key}"))
    }
}

#[cfg(windows)]
fn recycle_windows(path: &Path) -> std::io::Result<()> {
    #[repr(C)]
    struct SHFILEOPSTRUCTW {
        hwnd: isize,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: isize,
        lpsz_progress_title: *const u16,
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHFileOperationW(op: *mut SHFILEOPSTRUCTW) -> i32;
    }
    let raw = path.to_string_lossy();
    let cleaned = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let mut from: Vec<u16> = std::ffi::OsStr::new(cleaned).encode_wide().collect();
    from.push(0);
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        hwnd: 0,
        w_func: 3,
        p_from: from.as_ptr(),
        p_to: std::ptr::null(),
        f_flags: 0x40 | 0x10 | 0x04 | 0x400,
        f_any_operations_aborted: 0,
        h_name_mappings: 0,
        lpsz_progress_title: std::ptr::null(),
    };
    let rc = unsafe { SHFileOperationW(&mut op) };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("recycle failed: {rc}"),
        ))
    }
}

#[cfg(windows)]
fn message_box(text: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, flags: u32) -> i32;
    }
    let mut t: Vec<u16> = text.encode_utf16().collect();
    t.push(0);
    let mut c: Vec<u16> = "SmartZip".encode_utf16().collect();
    c.push(0);
    unsafe {
        MessageBoxW(0, t.as_ptr(), c.as_ptr(), 0x40);
    }
}

pub fn clipboard_text() -> Option<String> {
    #[cfg(windows)]
    unsafe {
        #[link(name = "user32")]
        extern "system" {
            fn OpenClipboard(hwnd: isize) -> i32;
            fn CloseClipboard() -> i32;
            fn GetClipboardData(format: u32) -> isize;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalLock(h: isize) -> *const u16;
            fn GlobalUnlock(h: isize) -> i32;
        }
        if OpenClipboard(0) == 0 {
            return None;
        }
        let handle = GetClipboardData(13);
        let mut out = None;
        if handle != 0 {
            let ptr = GlobalLock(handle);
            if !ptr.is_null() {
                let mut len = 0;
                while *ptr.add(len) != 0 && len < 4096 {
                    len += 1;
                }
                out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len)));
                GlobalUnlock(handle);
            }
        }
        CloseClipboard();
        out
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(test)]
mod reveal_tests {
    use super::*;

    #[test]
    fn files_are_selected_not_launched() {
        let file = std::env::current_exe().unwrap();
        let args = reveal_args(&file);
        assert!(args[0].starts_with("/select,"), "{args:?}");
        let dir = file.parent().unwrap();
        assert_eq!(reveal_args(dir), vec![dir.display().to_string()]);
    }

    #[test]
    fn disk_space_query_returns_bytes_for_temp() {
        let free = available_bytes(&std::env::temp_dir()).expect("free space");
        assert!(free > 0);
        assert!(has_enough_space(free, 1));
        assert!(!has_enough_space(10, 11));
    }

    #[test]
    fn icon_path_expands_smartzipdir() {
        let app = PathBuf::from(r"C:\Tool\SmartZip");
        assert_eq!(
            resolve_icon_path(&app, r"%SmartZipDir%\SmartZip.exe"),
            Some(app.join("SmartZip.exe"))
        );
        assert_eq!(resolve_icon_path(&app, ""), None);
    }

    #[test]
    fn theme_and_menu_checks_do_not_need_reg_exe() {
        let start = std::time::Instant::now();
        for _ in 0..50 {
            let _ = system_uses_dark();
            let _ = context_menu_registered(r"HKCU\SOFTWARE\Classes\*\shell\UnZip");
        }
        assert!(
            start.elapsed().as_millis() < 100,
            "50 theme/menu checks took {} ms",
            start.elapsed().as_millis()
        );
    }
}
