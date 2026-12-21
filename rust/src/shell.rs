use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

pub fn no_gui() -> bool {
    std::env::var("SMARTZIP_NO_GUI").ok().as_deref() == Some("1")
}

pub fn recycle_or_delete(path: &Path, permanent: bool) -> std::io::Result<()> {
    if permanent {
        if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    } else {
        recycle(path)
    }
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
    let items = [
        (r"HKCU\SOFTWARE\Classes\AllFilesystemObjects\shell\OpenZip", "用7-Zip打开", "o", open),
        (r"HKCU\SOFTWARE\Classes\*\shell\UnZip", "智能解压", "x", unzip),
        (r"HKCU\SOFTWARE\Classes\AllFilesystemObjects\shell\AddZip", "压缩", "a", add),
        (r"HKCU\SOFTWARE\Classes\*\shell\unZipCP", "手动指定代码页解压", "xc", unzip_cp),
    ];
    for (key, title, action, enable) in items {
        if enable {
            let cmd = format!("\"{}\" {action} \"%1\"", menu.display());
            reg_add(key, None, title)?;
            reg_add(&format!("{key}\\command"), None, &cmd)?;
        } else {
            let _ = Command::new("reg").args(["delete", key, "/f"]).status();
        }
    }
    Ok(())
}

pub fn context_menu_registered(key: &str) -> bool {
    Command::new("reg")
        .args(["query", key])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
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
    let items = [
        ("用7-Zip打开.lnk", "o", open),
        ("智能解压.lnk", "x", unzip),
        ("压缩.lnk", "a", add),
        ("手动指定代码页解压.lnk", "xc", unzip_cp),
    ];
    for (name, action, enable) in items {
        let lnk = sendto.join(name);
        if enable {
            create_shortcut(&lnk, &exe, action)?;
        } else {
            let _ = fs::remove_file(lnk);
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
    let status = Command::new("powershell")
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
}
