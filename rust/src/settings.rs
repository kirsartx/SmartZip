use crate::extract::{
    batch_warnings, extract_paths_with_progress, report_details, summarize_batch, ExtractOptions,
    ExtractReport, Progress,
};
use crate::ini::{load_config, resolve_zip_dir, save_config, zip_dir_has_7z, Config, PairRule};
use crate::shell::{
    context_menu_registered, message, no_gui, register_context_menu_flags, register_sendto_flags,
    sendto_registered,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
use std::sync::Mutex;

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

static APP_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static STATE: Mutex<Option<UiState>> = Mutex::new(None);
static DIRTY: AtomicBool = AtomicBool::new(false);
static BUILDING: AtomicBool = AtomicBool::new(false);
static DPI: AtomicI32 = AtomicI32::new(96);
static BUSY: AtomicBool = AtomicBool::new(false);
static PROGRESS: Mutex<String> = Mutex::new(String::new());
static DONE: Mutex<Option<ExtractReport>> = Mutex::new(None);
static CURRENT: Mutex<Option<Progress>> = Mutex::new(None);

const WM_APP_PROGRESS: u32 = 0x8001;
const WM_APP_DONE: u32 = 0x8002;
const UI_KEY: &str = "Software\\SmartZip\\Rust";
static TOOLTIP: AtomicIsize = AtomicIsize::new(0);
static PAGE_BRUSH: AtomicIsize = AtomicIsize::new(0);
static DARK_THEME: AtomicBool = AtomicBool::new(false);
static PAGE_COLOR: AtomicI32 = AtomicI32::new(-1);
static FONT: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone)]
struct UiState {
    cfg: Config,
    passwords: Vec<String>,
    exclude_ext: Vec<String>,
    exclude_name: Vec<String>,
    delete_exp: Vec<String>,
    rename_ext: Vec<String>,
    rename_name: Vec<String>,
    rename_exp: Vec<String>,
    ext: Vec<String>,
    ext_exp: Vec<String>,
    ext_for_open: Vec<String>,
}

const WM_DROPFILES: u32 = 0x0233;
const WM_COMMAND: u32 = 0x0111;
const WM_CLOSE: u32 = 0x0010;
const WM_DESTROY: u32 = 0x0002;
const WM_NOTIFY: u32 = 0x004E;
const WM_KEYDOWN: u32 = 0x0100;
const WM_SETTEXT: u32 = 0x000C;
const WM_GETTEXT: u32 = 0x000D;
const WM_GETTEXTLENGTH: u32 = 0x000E;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;
const CB_ADDSTRING: u32 = 0x0143;
const CB_RESETCONTENT: u32 = 0x014B;
const CB_GETCURSEL: u32 = 0x0147;
const CB_SETCURSEL: u32 = 0x014E;
const CB_FINDSTRINGEXACT: u32 = 0x0158;
const CB_SETCUEBANNER: u32 = 0x1703;
const TCM_INSERTITEMW: u32 = 0x133E;
const TCM_GETCURSEL: u32 = 0x130B;
const TCM_SETCURSEL: u32 = 0x130C;
const TCN_SELCHANGE: i32 = -551;
const UDM_SETRANGE32: u32 = 0x046F;
const UDM_SETPOS32: u32 = 0x0471;
const TTM_ADDTOOLW: u32 = 0x0432;
const TTM_SETMAXTIPWIDTH: u32 = 0x0418;
const BN_CLICKED: u32 = 0;
const EN_CHANGE: u32 = 0x0300;
const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const WS_TABSTOP: u32 = 0x0001_0000;

const IDC_TAB: i32 = 2000;
const IDC_STATUS: i32 = 2001;
const IDC_CANCEL: i32 = 2002;
const IDC_RELOAD: i32 = 2003;
const IDC_APPLY: i32 = 2004;
const IDC_OK: i32 = 2005;

const CHECK_IDS: [i32; 10] = [111, 112, 113, 114, 115, 116, 117, 121, 302, 303];
const EDIT_IDS: [i32; 12] = [102, 105, 119, 305, 307, 402, 405, 407, 409, 411, 413, 415];
const COMBO_IDS: [i32; 10] = [108, 202, 205, 208, 211, 214, 217, 502, 505, 508];

pub fn show_settings(app_dir: &Path) -> i32 {
    let ini = app_dir.join("SmartZip.ini");
    if !ini.exists() {
        let _ = save_config(app_dir, &Config::default());
    }
    if no_gui() {
        println!("{}", ini.display());
        return 0;
    }
    *APP_DIR.lock().unwrap() = Some(app_dir.to_path_buf());
    let cfg = load_config(app_dir);
    *STATE.lock().unwrap() = Some(UiState {
        passwords: cfg.passwords.clone(),
        exclude_ext: cfg.exclude_ext.clone(),
        exclude_name: cfg.exclude_name.clone(),
        delete_exp: cfg.delete_exp.clone(),
        rename_ext: pairs_to_text(&cfg.rename_ext),
        rename_name: pairs_to_text(&cfg.rename_name),
        rename_exp: pairs_to_text(&cfg.rename_exp),
        ext: cfg.extensions.clone(),
        ext_exp: cfg.extension_regex.clone(),
        ext_for_open: cfg.ext_for_open.clone(),
        cfg,
    });
    #[cfg(windows)]
    {
        run_window()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

fn pairs_to_text(items: &[PairRule]) -> Vec<String> {
    items
        .iter()
        .map(|p| format!("{}<--->{}", p.left, p.right))
        .collect()
}

fn text_to_pairs(items: &[String]) -> Vec<PairRule> {
    items
        .iter()
        .filter_map(|raw| {
            raw.split_once("<--->").map(|(left, right)| PairRule {
                left: left.to_string(),
                right: right.to_string(),
            })
        })
        .collect()
}

#[cfg(windows)]
fn sc(v: i32) -> i32 {
    v * DPI.load(Ordering::Relaxed) / 96
}

#[cfg(windows)]
fn run_window() -> i32 {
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
    #[repr(C)]
    struct INITCOMMONCONTROLSEX {
        dw_size: u32,
        dw_icc: u32,
    }
    #[link(name = "comctl32")]
    extern "system" {
        fn InitCommonControlsEx(icc: *const INITCOMMONCONTROLSEX) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(class: *const WNDCLASSW) -> u16;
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
        fn UpdateWindow(hwnd: isize) -> i32;
        fn GetMessageW(msg: *mut MSG, hwnd: isize, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const MSG) -> i32;
        fn DispatchMessageW(msg: *const MSG) -> isize;
        fn IsDialogMessageW(hwnd: isize, msg: *mut MSG) -> i32;
        fn PostQuitMessage(code: i32);
        fn LoadCursorW(instance: isize, name: usize) -> isize;
        fn LoadIconW(instance: isize, name: usize) -> isize;
        fn DestroyWindow(hwnd: isize) -> i32;
        fn GetDpiForSystem() -> u32;
        fn SetProcessDPIAware() -> i32;
        fn GetSysColorBrush(index: i32) -> isize;
        fn GetSysColor(index: i32) -> u32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn SetBkColor(hdc: isize, color: u32) -> u32;
        fn SetTextColor(hdc: isize, color: u32) -> u32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn DragAcceptFiles(hwnd: isize, accept: i32);
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }

    unsafe extern "system" fn wnd_proc(hwnd: isize, msg: u32, w: usize, l: isize) -> isize {
        match msg {
            WM_DROPFILES => {
                let files = dropped_files(w);
                handle_files(hwnd, &files);
                0
            }
            WM_APP_PROGRESS => {
                let text = PROGRESS.lock().unwrap().clone();
                set_status(hwnd, &text);
                0
            }
            WM_APP_DONE => {
                finish_files(hwnd);
                0
            }
            0x0113 => {
                show_live_progress(hwnd);
                0
            }
            WM_NOTIFY => {
                #[repr(C)]
                struct NMHDR {
                    hwnd_from: isize,
                    id_from: usize,
                    code: i32,
                }
                let hdr = &*(l as *const NMHDR);
                if hdr.id_from as i32 == IDC_TAB && hdr.code == TCN_SELCHANGE {
                    show_tab(hwnd, current_tab(hwnd));
                }
                0
            }
            WM_CTLCOLORSTATIC => {
                let id = GetDlgCtrlID(l);
                if id > 0 && id < 1000 {
                    let brush = PAGE_BRUSH.load(Ordering::Relaxed);
                    if brush != 0 {
                        if DARK_THEME.load(Ordering::Relaxed) {
                            SetTextColor(w as isize, 0x00F0_F0F0);
                        }
                        SetBkColor(w as isize, PAGE_COLOR.load(Ordering::Relaxed) as u32);
                        return brush;
                    }
                    SetBkColor(w as isize, GetSysColor(5));
                    return GetSysColorBrush(5);
                }
                DefWindowProcW(hwnd, msg, w, l)
            }
            WM_COMMAND => {
                let id = (w & 0xFFFF) as i32;
                let code = ((w >> 16) & 0xFFFF) as u32;
                if code == BN_CLICKED && CHECK_IDS.contains(&id) {
                    if id == 121 {
                        fill_passwords(hwnd);
                        return 0;
                    }
                    mark_dirty(hwnd);
                    update_dependents(hwnd);
                    return 0;
                }
                if code == EN_CHANGE {
                    if id == 122 {
                        fill_passwords(hwnd);
                        return 0;
                    }
                    if EDIT_IDS.contains(&id) {
                        mark_dirty(hwnd);
                    }
                    if id == 102 && !BUILDING.load(Ordering::Relaxed) {
                        check_zip_dir(hwnd);
                    }
                    return 0;
                }
                if code != BN_CLICKED {
                    return 0;
                }
                match id {
                    IDC_CANCEL | 2 => request_close(hwnd),
                    IDC_RELOAD => {
                        if BUSY.load(Ordering::Relaxed) {
                            set_status(hwnd, "正在解压，请等待结束后再重载");
                        } else if confirm_discard(hwnd) {
                            if let Ok(exe) = std::env::current_exe() {
                                let _ = Command::new(exe).spawn();
                            }
                            DestroyWindow(hwnd);
                        }
                    }
                    IDC_APPLY => {
                        save_from_ui(hwnd);
                    }
                    IDC_OK | 1 => {
                        if save_from_ui(hwnd) {
                            DestroyWindow(hwnd);
                        }
                    }
                    _ => handle_command(hwnd, id),
                }
                0
            }
            WM_CLOSE => {
                request_close(hwnd);
                0
            }
            WM_DESTROY => {
                save_window_state(hwnd);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }

    let existing = {
        let class = wide("SmartZipRustWindow");
        unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) }
    };
    if existing != 0 {
        unsafe {
            ShowWindow(existing, 9);
            SetForegroundWindow(existing);
        }
        return 0;
    }

    let class_name = wide("SmartZipRustWindow");
    let title = wide("SmartZip");
    unsafe {
        SetProcessDPIAware();
        DPI.store(GetDpiForSystem().max(96) as i32, Ordering::Relaxed);
        DARK_THEME.store(crate::shell::system_uses_dark(), Ordering::Relaxed);
        let icc = INITCOMMONCONTROLSEX {
            dw_size: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dw_icc: 0x0000_0008 | 0x0000_0010 | 0x0000_0020 | 0x0000_0004 | 0x0000_0001,
        };
        InitCommonControlsEx(&icc);
        let instance = GetModuleHandleW(std::ptr::null());
        let class = WNDCLASSW {
            style: 0,
            lpfn_wnd_proc: Some(wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: instance,
            h_icon: LoadIconW(instance, 1),
            h_cursor: LoadCursorW(0, 32512),
            hbr_background: if DARK_THEME.load(Ordering::Relaxed) { 1 } else { 16 },
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
        };
        RegisterClassW(&class);
        let (pos_x, pos_y) = saved_position().unwrap_or((sc(180), sc(80)));
        let hwnd = CreateWindowExW(
            0x0001_0000,
            class_name.as_ptr(),
            title.as_ptr(),
            0x00CA_0000,
            pos_x,
            pos_y,
            sc(520),
            sc(580),
            0,
            0,
            instance,
            0,
        );
        if hwnd == 0 {
            message("无法创建设置窗口");
            return 1;
        }
        BUILDING.store(true, Ordering::Relaxed);
        create_font();
        build_ui(hwnd);
        BUILDING.store(false, Ordering::Relaxed);
        DIRTY.store(false, Ordering::Relaxed);
        DragAcceptFiles(hwnd, 1);
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        let tab = reg_get(UI_KEY, "Tab").map(|v| v as i32).filter(|t| (0..6).contains(t)).unwrap_or(0);
        select_tab(hwnd, tab);
        apply_page_theme(hwnd);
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
            if msg.message == WM_KEYDOWN && msg.w_param == 0x0D {
                if let Some(add_id) = focused_combo_add_button() {
                    handle_command(hwnd, add_id);
                    continue;
                }
            }
            if msg.message == WM_KEYDOWN && GetKeyState(0x11) < 0 {
                if msg.w_param == 0x53 {
                    save_from_ui(hwnd);
                    continue;
                }
                if msg.w_param == 0x09 {
                    let step = if GetKeyState(0x10) < 0 { 5 } else { 1 };
                    select_tab(hwnd, (current_tab(hwnd) + step) % 6);
                    continue;
                }
            }
            if IsDialogMessageW(hwnd, &mut msg) != 0 {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    0
}

#[cfg(windows)]
fn apply_page_theme(hwnd: isize) {
    if DARK_THEME.load(Ordering::Relaxed) {
        #[link(name = "gdi32")]
        extern "system" {
            fn CreateSolidBrush(color: u32) -> isize;
        }
        PAGE_COLOR.store(0x0020_2020, Ordering::Relaxed);
        PAGE_BRUSH.store(unsafe { CreateSolidBrush(0x0020_2020) }, Ordering::Relaxed);
    } else {
        sample_page_color(hwnd);
    }
}

#[cfg(windows)]
fn sample_page_color(hwnd: isize) {
    #[link(name = "user32")]
    extern "system" {
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
        fn GetClientRect(hwnd: isize, rect: *mut [i32; 4]) -> i32;
        fn RedrawWindow(hwnd: isize, rect: isize, rgn: isize, flags: u32) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn GetPixel(hdc: isize, x: i32, y: i32) -> u32;
        fn CreateSolidBrush(color: u32) -> isize;
    }
    unsafe {
        let tab = GetDlgItem(hwnd, IDC_TAB);
        let mut rc = [0i32; 4];
        GetClientRect(tab, &mut rc);
        let dc = GetDC(tab);
        let color = GetPixel(dc, rc[2] - sc(24), rc[3] - sc(24));
        ReleaseDC(tab, dc);
        if color == 0xFFFF_FFFF {
            return;
        }
        PAGE_COLOR.store(color as i32, Ordering::Relaxed);
        PAGE_BRUSH.store(CreateSolidBrush(color), Ordering::Relaxed);
        RedrawWindow(hwnd, 0, 0, 0x0001 | 0x0004 | 0x0080 | 0x0100);
    }
}

#[cfg(windows)]
fn focused_combo_add_button() -> Option<i32> {
    unsafe {
        let focus = GetFocus();
        if focus == 0 {
            return None;
        }
        let parent = GetParent(focus);
        let id = GetDlgCtrlID(parent);
        if COMBO_IDS.contains(&id) {
            Some(id + 1)
        } else {
            None
        }
    }
}

#[cfg(windows)]
fn build_ui(hwnd: isize) {
    let tab = create_child(
        hwnd,
        "SysTabControl32",
        "",
        8,
        8,
        490,
        460,
        IDC_TAB,
        0x5000_0000 | 0x0400_0000 | WS_TABSTOP,
    );
    for (i, name) in ["主要", "处理", "其他", "自定义", "关联", "关于"]
        .iter()
        .enumerate()
    {
        insert_tab(tab, i as i32, name);
    }
    create_tooltip(hwnd);
    let cfg = STATE.lock().unwrap().clone().unwrap().cfg;
    let state = STATE.lock().unwrap().clone().unwrap();

    label(hwnd, 20, 48, "7-zip路径", 101);
    edit(hwnd, 110, 44, 250, &cfg.zip_dir, 102);
    button(hwnd, 368, 44, 56, "载入", 103);
    label(hwnd, 20, 80, "解压路径", 104);
    edit(hwnd, 110, 76, 250, &cfg.target_dir, 105);
    button(hwnd, 368, 76, 56, "载入", 106);
    label(hwnd, 20, 112, "密码列表", 107);
    combo(hwnd, 110, 108, 200, 108);
    button(hwnd, 318, 108, 50, "增加", 109);
    button(hwnd, 372, 108, 50, "删除", 110);
    edit(hwnd, 110, 136, 140, "", 122);
    check(hwnd, 256, 136, 90, "显示密码", 121, false);
    button(hwnd, 348, 136, 50, "上移", 123);
    button(hwnd, 402, 136, 50, "下移", 124);
    fill_passwords(hwnd);
    check(hwnd, 20, 176, 200, "解压嵌套压缩包", 111, cfg.nesting);
    check(hwnd, 240, 176, 180, "解压嵌套文件夹", 112, cfg.nesting_multi);
    label(hwnd, 20, 200, "嵌套文件夹只检查第一层，避免解开游戏或软件的资源包。", 125);
    check(hwnd, 20, 224, 230, "解压后将源文件移入回收站", 113, cfg.del_source);
    check(hwnd, 250, 224, 230, "仅将含密码的源文件移入回收站", 114, cfg.del_when_has_pass);
    label(hwnd, 20, 248, "只有完全成功才会移入回收站；失败、警告和分卷都会保留。", 126);
    check(hwnd, 20, 272, 220, "解压后打开输出目录", 115, cfg.open_output_dir);
    check(hwnd, 20, 300, 200, "自动添加密码", 116, cfg.auto_add_pass);
    check(hwnd, 20, 328, 200, "密码动态排序", 117, cfg.dynamic_pass_sort);
    label(hwnd, 20, 360, "删除非常用密码", 118);
    number(hwnd, 250, 356, 80, cfg.auto_remove_pass, 3600, 119, 151);
    button(hwnd, 20, 392, 180, "从文本文件中导入密码", 120);

    combo_row(hwnd, 48, "排除后缀名", 201, 202, 203);
    combo_row(hwnd, 80, "排除文件名", 204, 205, 206);
    combo_row(hwnd, 112, "删除正则", 207, 208, 209);
    combo_row(hwnd, 156, "改名后缀名", 210, 211, 212);
    combo_row(hwnd, 188, "改名文件名", 213, 214, 215);
    combo_row(hwnd, 220, "改名正则", 216, 217, 218);
    label(hwnd, 20, 260, "改名部分必需包含 <--->", 219);
    label(hwnd, 20, 282, "符号前面是搜索词,后面是替换词", 220);
    fill_combo(hwnd, 202, &state.exclude_ext);
    fill_combo(hwnd, 205, &state.exclude_name);
    fill_combo(hwnd, 208, &state.delete_exp);
    fill_combo(hwnd, 211, &state.rename_ext);
    fill_combo(hwnd, 214, &state.rename_name);
    fill_combo(hwnd, 217, &state.rename_exp);

    label(hwnd, 20, 48, "分卷：同组只解压一次（从首卷开始）。", 301);
    check(hwnd, 20, 80, 240, "解压前完整测试压缩包", 302, cfg.test);
    check(hwnd, 20, 108, 200, "启用测试日志", 303, cfg.cmd_log);
    label(hwnd, 20, 144, "日志等级", 304);
    number(hwnd, 250, 140, 80, cfg.log_level, 5, 305, 351);
    label(hwnd, 20, 176, "隐藏运行", 306);
    number(hwnd, 250, 172, 80, cfg.hide_run_size, 3600, 307, 352);
    button(hwnd, 20, 216, 100, "查看日志", 308);
    button(hwnd, 130, 216, 120, "查看测试日志", 309);
    button(hwnd, 260, 216, 120, "查看诊断日志", 310);
    button(hwnd, 20, 256, 100, "更多设置", 311);
    button(hwnd, 130, 256, 100, "恢复默认", 312);
    button(hwnd, 240, 256, 120, "导入旧配置", 313);

    label(hwnd, 20, 48, "图标路径", 401);
    edit(hwnd, 110, 44, 250, &cfg.icon, 402);
    button(hwnd, 368, 44, 56, "载入", 403);
    label(hwnd, 20, 80, "openZip参数", 404);
    edit(hwnd, 110, 76, 300, &cfg.open_add_args, 405);
    label(hwnd, 20, 112, "addZip参数", 406);
    edit(hwnd, 110, 108, 300, &cfg.add_args, 407);
    label(hwnd, 20, 144, "openZip名称", 408);
    edit(hwnd, 110, 140, 300, &cfg.open_name, 409);
    label(hwnd, 20, 176, "unZip名称", 410);
    edit(hwnd, 110, 172, 300, &cfg.unzip_name, 411);
    label(hwnd, 20, 208, "addZip名称", 412);
    edit(hwnd, 110, 204, 300, &cfg.add_name, 413);
    label(hwnd, 20, 240, "unZipCP名称", 414);
    edit(hwnd, 110, 236, 300, &cfg.unzip_cp_name, 415);

    combo_row(hwnd, 48, "格式", 501, 502, 503);
    combo_row(hwnd, 80, "格式正则", 504, 505, 506);
    combo_row(hwnd, 112, "打开格式", 507, 508, 509);
    fill_combo(hwnd, 502, &state.ext);
    fill_combo(hwnd, 505, &state.ext_exp);
    fill_combo(hwnd, 508, &state.ext_for_open);
    group(hwnd, 20, 156, 200, 220, "右键菜单", 510);
    check(hwnd, 36, 180, 160, &cfg.open_name, 511, context_menu_registered(r"HKCU\SOFTWARE\Classes\AllFilesystemObjects\shell\OpenZip"));
    check(hwnd, 36, 208, 160, &cfg.unzip_name, 512, context_menu_registered(r"HKCU\SOFTWARE\Classes\*\shell\UnZip"));
    check(hwnd, 36, 236, 160, &cfg.add_name, 513, context_menu_registered(r"HKCU\SOFTWARE\Classes\AllFilesystemObjects\shell\AddZip"));
    check(hwnd, 36, 264, 160, &cfg.unzip_cp_name, 514, context_menu_registered(r"HKCU\SOFTWARE\Classes\*\shell\unZipCP"));
    button(hwnd, 36, 300, 70, "注册", 515);
    group(hwnd, 236, 156, 200, 220, "发送到菜单", 516);
    check(hwnd, 252, 180, 160, &cfg.open_name, 517, sendto_registered(&format!("{}.lnk", cfg.open_name)));
    check(hwnd, 252, 208, 160, &cfg.unzip_name, 518, sendto_registered(&format!("{}.lnk", cfg.unzip_name)));
    check(hwnd, 252, 236, 160, &cfg.add_name, 519, sendto_registered(&format!("{}.lnk", cfg.add_name)));
    check(hwnd, 252, 264, 160, &cfg.unzip_cp_name, 520, sendto_registered(&format!("{}.lnk", cfg.unzip_cp_name)));
    button(hwnd, 252, 300, 70, "注册", 521);

    label(hwnd, 20, 56, "SmartZip 3.6 Kirs.13 Rust", 601);
    let zip_dir = APP_DIR
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|dir| resolve_zip_dir(&cfg, dir))
        .map(|p| p.display().to_string());
    let zip_line = match &zip_dir {
        Some(p) => format!("路径: {p}"),
        None => "路径: 未找到 7-Zip，请在“主要”里设置".to_string(),
    };
    label(hwnd, 20, 88, &zip_line, 602);
    label(hwnd, 20, 128, "相关链接", 603);
    button(hwnd, 20, 156, 80, "GitHub", 604);
    button(hwnd, 110, 156, 80, "Release", 605);
    button(hwnd, 200, 156, 140, "7-Zip Zstandard", 606);

    button(hwnd, 12, 478, 70, "取消", IDC_CANCEL);
    button(hwnd, 88, 478, 70, "重载", IDC_RELOAD);
    button(hwnd, 340, 478, 70, "应用", IDC_APPLY);
    create_child(hwnd, "BUTTON", "确定", 416, 478, 70, 26, IDC_OK, 0x5000_0001 | WS_TABSTOP);
    create_child(
        hwnd,
        "msctls_statusbar32",
        "",
        0,
        0,
        0,
        0,
        IDC_STATUS,
        0x5000_0000,
    );
    if zip_dir.is_none() {
        set_status(hwnd, "未找到 7-Zip，请先设置 7-zip路径");
    } else {
        set_status(hwnd, "拖入文件触发智能解压");
    }

    add_tips(hwnd);
    update_dependents(hwnd);
    refresh_log_buttons(hwnd);
}

#[cfg(windows)]
fn add_tips(hwnd: isize) {
    let tips: &[(i32, &str)] = &[
        (102, "%SmartZipDir% 为相对路径\n其代表 SmartZip 所在文件夹,不包括最后的 \\"),
        (105, "为空时默认为当前文件夹"),
        (108, "解压时按顺序尝试这些密码\n输入后按回车或点“增加”"),
        (111, "嵌套源包仅在完全干净成功后移入回收站，且仅针对单文件"),
        (112, "只检查第一层文件夹；嵌套源包仅在完全干净成功后移入回收站"),
        (113, "仅在完全干净成功（无警告）时处理；警告与失败均保留源包；分卷永不自动处理"),
        (114, "不需要选中左侧选项；同样仅完全干净成功时生效"),
        (115, "成功解压后自动在资源管理器中打开输出文件夹"),
        (116, "解压成功后把用过的密码加入密码列表"),
        (117, "把使用次数最多的排在前面"),
        (119, "为0时禁用\n密码总数超过值的部分会被删除\n需要启用上面两项任意一项"),
        (120, "每行一个密码；也可导入旧版本ini密码"),
        (121, "默认遮住密码，勾选后才显示原文"),
        (122, "输入关键字筛选密码；增加时也用这里的内容"),
        (123, "把当前密码上移"),
        (124, "把当前密码下移"),
        (312, "恢复默认选项，但保留 7-Zip 路径、解压路径和密码库"),
        (313, "从旧的 SmartZip.ini 导入设置和密码，点应用后保存"),
        (202, "不解压后缀名为此的文件"),
        (205, "不解压文件名包含此的文件"),
        (208, "在解压后删除符合的文件"),
        (211, "示例:mp+3<--->mp3,将后缀名为mp+3的替换为mp3"),
        (214, "示例:6666<--->,将文件名中的6666替换为空"),
        (217, "示例:^[ \\t]+<--->,将文件名前面的空格替换为空"),
        (302, "Rust 版解压时 7-Zip 已逐个文件校验 CRC，校验失败不会输出到目标目录\n此项保留以兼容原版配置，不会再额外测试一遍"),
        (303, "检查文件时的测试日志,与下文的日志等级无关"),
        (305, "关闭0/删除1/重命名2/命令行错误3/命令行正确4/其他5"),
        (307, "源文件大小(单位 MB)小于此值的会隐藏运行"),
        (311, "用记事本打开 SmartZip.ini"),
        (402, "为空则无图标, %SmartZipDir% 为相对路径"),
        (405, "当打开非压缩包会弹出新建压缩包的窗口,此为其参数"),
        (407, "压缩时的默认参数,两项都不能修改文件名\nzip为其后缀名可修改,不要移除引号"),
        (502, "此格式会被当作压缩包打开或解压"),
        (505, "此格式会尝试解压\n举例: ^\\d+$ 代表后缀名由纯数字组成"),
        (508, "此格式会当作压缩包打开"),
        (515, "按勾选项写入或移除右键菜单，立即生效"),
        (521, "如要修改菜单名称请在修改前先卸载(取消所有选中注册)\n否则可能出现多个菜单"),
        (IDC_RELOAD, "重新打开设置窗口"),
        (IDC_APPLY, "保存设置，窗口保持打开（Ctrl+S）"),
        (IDC_TAB, "Ctrl+Tab 切换到下一页，Ctrl+Shift+Tab 切换到上一页"),
        (IDC_OK, "保存设置并关闭（回车）"),
        (IDC_CANCEL, "不保存并关闭（Esc）"),
    ];
    for (id, text) in tips {
        let h = unsafe { GetDlgItem(hwnd, *id) };
        if h == 0 {
            continue;
        }
        add_tooltip(hwnd, h, text);
        if COMBO_IDS.contains(id) {
            let child = unsafe { GetWindow(h, 5) };
            if child != 0 {
                add_tooltip(hwnd, child, text);
            }
        }
    }
}

#[cfg(windows)]
fn combo_row(hwnd: isize, y: i32, title: &str, label_id: i32, combo_id: i32, add_id: i32) {
    label(hwnd, 20, y + 4, title, label_id);
    combo(hwnd, 110, y, 200, combo_id);
    button(hwnd, 318, y, 50, "增加", add_id);
    button(hwnd, 372, y, 50, "删除", add_id + 1000);
}

#[cfg(windows)]
fn handle_command(hwnd: isize, id: i32) {
    match id {
        103 => browse_into(hwnd, 102, true),
        106 => browse_into(hwnd, 105, true),
        403 => browse_into(hwnd, 402, false),
        109 => password_add(hwnd),
        110 => password_del(hwnd),
        121 => fill_passwords(hwnd),
        122 => fill_passwords(hwnd),
        123 => password_move(hwnd, -1),
        124 => password_move(hwnd, 1),
        120 => import_passwords(hwnd),
        312 => restore_defaults_ui(hwnd),
        313 => import_old_config(hwnd),
        203 => combo_add(hwnd, 202, ListKind::ExcludeExt),
        1203 => combo_del(hwnd, 202, ListKind::ExcludeExt),
        206 => combo_add(hwnd, 205, ListKind::ExcludeName),
        1206 => combo_del(hwnd, 205, ListKind::ExcludeName),
        209 => combo_add(hwnd, 208, ListKind::DeleteExp),
        1209 => combo_del(hwnd, 208, ListKind::DeleteExp),
        212 => combo_add(hwnd, 211, ListKind::RenameExt),
        1212 => combo_del(hwnd, 211, ListKind::RenameExt),
        215 => combo_add(hwnd, 214, ListKind::RenameName),
        1215 => combo_del(hwnd, 214, ListKind::RenameName),
        218 => combo_add(hwnd, 217, ListKind::RenameExp),
        1218 => combo_del(hwnd, 217, ListKind::RenameExp),
        308 => open_if_exists(hwnd, "log.txt"),
        309 => open_if_exists(hwnd, "cmdLog.txt"),
        310 => open_if_exists(hwnd, "SmartZip-diagnostics.log"),
        311 => open_if_exists(hwnd, "SmartZip.ini"),
        503 => combo_add(hwnd, 502, ListKind::Ext),
        1503 => combo_del(hwnd, 502, ListKind::Ext),
        506 => combo_add(hwnd, 505, ListKind::ExtExp),
        1506 => combo_del(hwnd, 505, ListKind::ExtExp),
        509 => combo_add(hwnd, 508, ListKind::ExtForOpen),
        1509 => combo_del(hwnd, 508, ListKind::ExtForOpen),
        515 => {
            if let Some(dir) = APP_DIR.lock().unwrap().clone() {
                match register_context_menu_flags(
                    &dir,
                    checked(hwnd, 511),
                    checked(hwnd, 512),
                    checked(hwnd, 513),
                    checked(hwnd, 514),
                ) {
                    Ok(()) => set_status(hwnd, "已更新右键菜单"),
                    Err(e) => {
                        set_status(hwnd, "右键菜单注册失败");
                        message(&e);
                    }
                }
            }
        }
        521 => {
            if let Some(dir) = APP_DIR.lock().unwrap().clone() {
                match register_sendto_flags(
                    &dir,
                    checked(hwnd, 517),
                    checked(hwnd, 518),
                    checked(hwnd, 519),
                    checked(hwnd, 520),
                ) {
                    Ok(()) => set_status(hwnd, "已更新发送到菜单"),
                    Err(e) => {
                        set_status(hwnd, "发送到菜单注册失败");
                        message(&e);
                    }
                }
            }
        }
        604 => open_url("https://github.com/kirsartx/SmartZip"),
        605 => open_url("https://github.com/kirsartx/SmartZip/releases/latest"),
        606 => open_url("https://github.com/mcmilk/7-Zip-zstd"),
        _ => {}
    }
}

#[derive(Clone, Copy)]
enum ListKind {
    #[allow(dead_code)]
    Password,
    ExcludeExt,
    ExcludeName,
    DeleteExp,
    RenameExt,
    RenameName,
    RenameExp,
    Ext,
    ExtExp,
    ExtForOpen,
}

fn needs_pair(kind: ListKind) -> bool {
    matches!(
        kind,
        ListKind::RenameExt | ListKind::RenameName | ListKind::RenameExp
    )
}

#[cfg(windows)]
fn combo_add(hwnd: isize, combo_id: i32, kind: ListKind) {
    let text = get_text(hwnd, combo_id).trim().to_string();
    if text.is_empty() {
        set_status(hwnd, "请先输入要增加的内容");
        return;
    }
    if needs_pair(kind) && !text.contains("<--->") {
        set_status(hwnd, "改名规则需要包含 <--->，例如 mp+3<--->mp3");
        return;
    }
    let mut status = String::new();
    if let Some(state) = STATE.lock().unwrap().as_mut() {
        let list = list_mut(state, kind);
        if let Some(pos) = list.iter().position(|x| x == &text) {
            unsafe {
                SendMessageW(GetDlgItem(hwnd, combo_id), CB_SETCURSEL, pos, 0);
            }
            status = "已存在，未重复添加".into();
        } else {
            list.push(text.clone());
            fill_combo(hwnd, combo_id, list);
            unsafe {
                SendMessageW(GetDlgItem(hwnd, combo_id), CB_SETCURSEL, list.len() - 1, 0);
            }
            status = format!("已增加「{}」，共 {} 项", shorten(&text), list.len());
        }
    }
    if status.starts_with("已增加") {
        mark_dirty(hwnd);
    }
    set_status(hwnd, &status);
}

#[cfg(windows)]
fn combo_del(hwnd: isize, combo_id: i32, kind: ListKind) {
    let mut idx = combo_sel(hwnd, combo_id);
    let text = get_text(hwnd, combo_id);
    if idx < 0 && !text.is_empty() {
        let w = wide(&text);
        idx = unsafe {
            SendMessageW(
                GetDlgItem(hwnd, combo_id),
                CB_FINDSTRINGEXACT,
                usize::MAX,
                w.as_ptr() as isize,
            ) as i32
        };
    }
    if idx < 0 {
        set_status(hwnd, "请先在下拉列表中选择要删除的项");
        return;
    }
    let mut removed = None;
    if let Some(state) = STATE.lock().unwrap().as_mut() {
        let list = list_mut(state, kind);
        if (idx as usize) < list.len() {
            let item = list.remove(idx as usize);
            fill_combo(hwnd, combo_id, list);
            removed = Some((item, list.len()));
        }
    }
    if let Some((item, left)) = removed {
        mark_dirty(hwnd);
        set_status(hwnd, &format!("已删除「{}」，剩余 {} 项", shorten(&item), left));
    }
}

fn shorten(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() > 24 {
        format!("{}…", chars[..24].iter().collect::<String>())
    } else {
        text.to_string()
    }
}

fn list_mut(state: &mut UiState, kind: ListKind) -> &mut Vec<String> {
    match kind {
        ListKind::Password => &mut state.passwords,
        ListKind::ExcludeExt => &mut state.exclude_ext,
        ListKind::ExcludeName => &mut state.exclude_name,
        ListKind::DeleteExp => &mut state.delete_exp,
        ListKind::RenameExt => &mut state.rename_ext,
        ListKind::RenameName => &mut state.rename_name,
        ListKind::RenameExp => &mut state.rename_exp,
        ListKind::Ext => &mut state.ext,
        ListKind::ExtExp => &mut state.ext_exp,
        ListKind::ExtForOpen => &mut state.ext_for_open,
    }
}

#[cfg(windows)]
fn save_from_ui(hwnd: isize) -> bool {
    let Some(dir) = APP_DIR.lock().unwrap().clone() else {
        return false;
    };
    let Some(mut state) = STATE.lock().unwrap().clone() else {
        return false;
    };
    state.cfg.zip_dir = get_text(hwnd, 102);
    state.cfg.target_dir = get_text(hwnd, 105);
    state.cfg.nesting = checked(hwnd, 111);
    state.cfg.nesting_multi = checked(hwnd, 112);
    state.cfg.del_source = checked(hwnd, 113);
    state.cfg.del_when_has_pass = checked(hwnd, 114);
    state.cfg.open_output_dir = checked(hwnd, 115);
    state.cfg.auto_add_pass = checked(hwnd, 116);
    state.cfg.dynamic_pass_sort = checked(hwnd, 117);
    state.cfg.auto_remove_pass = get_text(hwnd, 119).parse().unwrap_or(0);
    state.cfg.test = checked(hwnd, 302);
    state.cfg.cmd_log = checked(hwnd, 303);
    state.cfg.log_level = get_text(hwnd, 305).parse::<u32>().unwrap_or(0).min(5);
    state.cfg.hide_run_size = get_text(hwnd, 307).parse().unwrap_or(10);
    state.cfg.icon = get_text(hwnd, 402);
    state.cfg.open_add_args = get_text(hwnd, 405);
    state.cfg.add_args = get_text(hwnd, 407);
    state.cfg.open_name = get_text(hwnd, 409);
    state.cfg.unzip_name = get_text(hwnd, 411);
    state.cfg.add_name = get_text(hwnd, 413);
    state.cfg.unzip_cp_name = get_text(hwnd, 415);
    state.cfg.passwords = state.passwords.clone();
    state.cfg.exclude_ext = state.exclude_ext.clone();
    state.cfg.exclude_name = state.exclude_name.clone();
    state.cfg.delete_exp = state.delete_exp.clone();
    state.cfg.rename_ext = text_to_pairs(&state.rename_ext);
    state.cfg.rename_name = text_to_pairs(&state.rename_name);
    state.cfg.rename_exp = text_to_pairs(&state.rename_exp);
    state.cfg.extensions = state.ext.clone();
    state.cfg.extension_regex = state.ext_exp.clone();
    state.cfg.ext_for_open = state.ext_for_open.clone();
    match save_config(&dir, &state.cfg) {
        Ok(()) => {
            let found = resolve_zip_dir(&state.cfg, &dir).is_some();
            *STATE.lock().unwrap() = Some(state);
            clear_dirty(hwnd);
            if found {
                set_status(hwnd, "已保存设置");
            } else {
                set_status(hwnd, "已保存，但没找到 7-Zip，请检查 7-zip路径");
            }
            true
        }
        Err(err) => {
            set_status(hwnd, "保存失败");
            message(&format!("保存失败: {err}"));
            false
        }
    }
}

#[cfg(windows)]
fn mark_dirty(hwnd: isize) {
    if BUILDING.load(Ordering::Relaxed) {
        return;
    }
    if !DIRTY.swap(true, Ordering::Relaxed) {
        let t = wide("SmartZip *");
        unsafe {
            SetWindowTextW(hwnd, t.as_ptr());
        }
    }
}

#[cfg(windows)]
fn clear_dirty(hwnd: isize) {
    DIRTY.store(false, Ordering::Relaxed);
    let t = wide("SmartZip");
    unsafe {
        SetWindowTextW(hwnd, t.as_ptr());
    }
}

#[cfg(windows)]
fn confirm_discard(hwnd: isize) -> bool {
    if !DIRTY.load(Ordering::Relaxed) {
        return true;
    }
    match ask(hwnd, "设置已修改，是否先保存？", 0x23) {
        6 => save_from_ui(hwnd),
        7 => true,
        _ => false,
    }
}

#[cfg(windows)]
fn check_zip_dir(hwnd: isize) {
    let Some(dir) = APP_DIR.lock().unwrap().clone() else {
        return;
    };
    let raw = get_text(hwnd, 102);
    if raw.trim().is_empty() {
        set_status(hwnd, "7-zip路径为空，将自动查找常见安装位置");
    } else if zip_dir_has_7z(&raw, &dir) {
        set_status(hwnd, "已找到 7-Zip");
    } else {
        set_status(hwnd, "这个路径下没有 7z.exe");
    }
}

#[cfg(windows)]
fn select_tab(hwnd: isize, tab: i32) {
    unsafe {
        SendMessageW(GetDlgItem(hwnd, IDC_TAB), TCM_SETCURSEL, tab as usize, 0);
    }
    show_tab(hwnd, tab);
}

#[cfg(windows)]
fn saved_position() -> Option<(i32, i32)> {
    let x = reg_get(UI_KEY, "X")? as i32;
    let y = reg_get(UI_KEY, "Y")? as i32;
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(76),
            GetSystemMetrics(77),
            GetSystemMetrics(78),
            GetSystemMetrics(79),
        )
    };
    let margin = sc(120);
    if x >= vx && y >= vy && x <= vx + vw - margin && y <= vy + vh - margin {
        Some((x, y))
    } else {
        None
    }
}

#[cfg(windows)]
fn save_window_state(hwnd: isize) {
    let mut rect = [0i32; 4];
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    reg_set(UI_KEY, "X", rect[0] as u32);
    reg_set(UI_KEY, "Y", rect[1] as u32);
    reg_set(UI_KEY, "Tab", current_tab(hwnd).max(0) as u32);
}

#[cfg(windows)]
fn reg_get(key: &str, name: &str) -> Option<u32> {
    let key_w = wide(key);
    let name_w = wide(name);
    let mut data: u32 = 0;
    let mut size: u32 = 4;
    let rc = unsafe {
        RegGetValueW(
            0x8000_0001u32 as i32 as isize,
            key_w.as_ptr(),
            name_w.as_ptr(),
            0x0000_0010,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut u8,
            &mut size,
        )
    };
    (rc == 0).then_some(data)
}

#[cfg(windows)]
fn reg_set(key: &str, name: &str, value: u32) {
    let key_w = wide(key);
    let name_w = wide(name);
    unsafe {
        RegSetKeyValueW(
            0x8000_0001u32 as i32 as isize,
            key_w.as_ptr(),
            name_w.as_ptr(),
            4,
            &value as *const u32 as *const u8,
            4,
        );
    }
}

#[cfg(windows)]
fn request_close(hwnd: isize) {
    if BUSY.load(Ordering::Relaxed) {
        if ask(hwnd, "正在解压，要取消吗？\n\n取消后已解出的临时文件会被清理。", 0x24) == 6 {
            if let Some(p) = CURRENT.lock().unwrap().as_ref() {
                p.cancel.store(true, Ordering::Relaxed);
            }
            set_status(hwnd, "正在取消...");
        }
        return;
    }
    if confirm_discard(hwnd) {
        unsafe {
            DestroyWindow(hwnd);
        }
    }
}

#[cfg(windows)]
fn ask(hwnd: isize, text: &str, flags: u32) -> i32 {
    let t = wide(text);
    let c = wide("SmartZip");
    unsafe { MessageBoxW(hwnd, t.as_ptr(), c.as_ptr(), flags) }
}

#[cfg(windows)]
fn update_dependents(hwnd: isize) {
    let on = checked(hwnd, 116) || checked(hwnd, 117);
    unsafe {
        EnableWindow(GetDlgItem(hwnd, 119), on as i32);
        EnableWindow(GetDlgItem(hwnd, 151), on as i32);
        EnableWindow(GetDlgItem(hwnd, 118), on as i32);
    }
}

#[cfg(windows)]
fn refresh_log_buttons(hwnd: isize) {
    let Some(dir) = APP_DIR.lock().unwrap().clone() else {
        return;
    };
    for (id, name) in [
        (308, "log.txt"),
        (309, "cmdLog.txt"),
        (310, "SmartZip-diagnostics.log"),
    ] {
        unsafe {
            EnableWindow(GetDlgItem(hwnd, id), dir.join(name).exists() as i32);
        }
    }
}

#[cfg(windows)]
fn show_tab(hwnd: isize, tab: i32) {
    let ranges = [
        101..=160,
        201..=220,
        301..=360,
        401..=415,
        501..=521,
        601..=606,
    ];
    for (i, range) in ranges.iter().enumerate() {
        let show = if i as i32 == tab { SW_SHOW } else { SW_HIDE };
        for id in range.clone() {
            show_id(hwnd, id, show);
            if (201..=218).contains(&id) || (501..=509).contains(&id) {
                show_id(hwnd, id + 1000, show);
            }
        }
    }
    if tab == 2 {
        refresh_log_buttons(hwnd);
    }
}

#[cfg(windows)]
fn handle_files(hwnd: isize, files: &[PathBuf]) {
    let Some(dir) = APP_DIR.lock().unwrap().clone() else {
        return;
    };
    if files.is_empty() {
        return;
    }
    if BUSY.swap(true, Ordering::Relaxed) {
        set_status(hwnd, "正在处理中,请等待结束后再拖入");
        return;
    }
    set_status(hwnd, &format!("准备解压 {} 个文件...", files.len()));
    let files = files.to_vec();
    let progress = Progress::default();
    *CURRENT.lock().unwrap() = Some(progress.clone());
    unsafe {
        SetTimer(hwnd, 1, 200, 0);
    }
    let options = ExtractOptions {
        app_dir: dir,
        codepage: None,
        clipboard: crate::shell::clipboard_text(),
        ask_password: Some(crate::dialogs::ask_password),
        progress: Some(progress),
    };
    std::thread::spawn(move || {
        let report = extract_paths_with_progress(
            &files,
            &options,
            |index, total, path| {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                *PROGRESS.lock().unwrap() =
                    format!("正在解压 {index}/{total}：{}", shorten(&name));
                unsafe {
                    PostMessageW(hwnd, WM_APP_PROGRESS, 0, 0);
                }
            },
        );
        *DONE.lock().unwrap() = Some(report);
        unsafe {
            PostMessageW(hwnd, WM_APP_DONE, 0, 0);
        }
    });
}

#[cfg(windows)]
fn finish_files(hwnd: isize) {
    BUSY.store(false, Ordering::Relaxed);
    *CURRENT.lock().unwrap() = None;
    unsafe {
        KillTimer(hwnd, 1);
    }
    let Some(report) = DONE.lock().unwrap().take() else {
        return;
    };
    let (ok, failed) = summarize_batch(&report.messages);
    let warned = batch_warnings(&report.messages).len();
    let mut summary = format!("处理完成：成功 {ok} 个");
    if failed > 0 {
        summary.push_str(&format!("，失败 {failed} 个"));
    }
    if warned > 0 {
        summary.push_str(&format!("，{warned} 个有警告"));
    }
    if failed == 0 && warned == 0 {
        summary.push_str("，可继续拖入");
    }
    set_status(hwnd, &summary);
    let details = report_details(&report.messages);
    if !details.is_empty() {
        ask(hwnd, &details, if failed > 0 { 0x30 } else { 0x40 });
    }
    refresh_log_buttons(hwnd);
}

#[cfg(windows)]
fn show_live_progress(hwnd: isize) {
    if let Some(p) = CURRENT.lock().unwrap().as_ref() {
        let label = p.label.lock().unwrap().clone();
        if !label.is_empty() {
            let pct = p.percent.load(Ordering::Relaxed);
            let text = if p.cancel.load(Ordering::Relaxed) {
                "正在取消...".to_string()
            } else {
                format!("正在解压 {label}  {pct}%")
            };
            set_status(hwnd, &text);
        }
    }
}

#[cfg(windows)]
fn open_if_exists(hwnd: isize, name: &str) {
    if let Some(dir) = APP_DIR.lock().unwrap().clone() {
        let path = dir.join(name);
        if path.exists() {
            let _ = Command::new("cmd")
                .args(["/C", "start", "", &path.to_string_lossy()])
                .spawn();
        } else {
            set_status(hwnd, &format!("还没有 {name}"));
        }
    }
}

fn open_url(url: &str) {
    let _ = Command::new("cmd").args(["/C", "start", url]).spawn();
}

#[cfg(windows)]
fn import_passwords(hwnd: isize) {
    let Some(path) = pick_file(hwnd, "*.txt;*.ini") else {
        return;
    };
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let is_ini = path
        .extension()
        .map(|e| e.eq_ignore_ascii_case("ini"))
        .unwrap_or(false);
    let lines: Vec<String> = if is_ini {
        let mut in_section = false;
        text.lines()
            .filter_map(|l| {
                let l = l.trim();
                if l.starts_with('[') {
                    in_section = l.eq_ignore_ascii_case("[password]");
                    return None;
                }
                if in_section {
                    l.split_once('=').map(|(_, v)| v.trim().to_string())
                } else {
                    None
                }
            })
            .collect()
    } else {
        text.lines()
            .map(|s| s.trim().trim_start_matches('\u{feff}').to_string())
            .collect()
    };
    let mut added = 0;
    let mut total = 0;
    if let Some(state) = STATE.lock().unwrap().as_mut() {
        for line in lines {
            if !line.is_empty() && !state.passwords.iter().any(|p| p == &line) {
                state.passwords.push(line);
                added += 1;
            }
        }
        total = state.passwords.len();
        fill_passwords(hwnd);
    }
    if added > 0 {
        mark_dirty(hwnd);
    }
    set_status(
        hwnd,
        &format!("导入 {added} 个新密码，共 {total} 个，点“应用”保存"),
    );
}

#[cfg(windows)]
fn browse_into(hwnd: isize, edit_id: i32, folder: bool) {
    let picked = if folder {
        pick_folder(hwnd)
    } else {
        pick_file(hwnd, "*.ico;*.exe")
    };
    if let Some(path) = picked {
        set_text(hwnd, edit_id, &path.to_string_lossy());
    }
}

#[cfg(windows)]
fn create_child(
    parent: isize,
    class: &str,
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    id: i32,
    style: u32,
) -> isize {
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
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }
    let class_w = wide(class);
    let text_w = wide(text);
    unsafe {
        let h = CreateWindowExW(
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
        let font = FONT.load(Ordering::Relaxed);
        if h != 0 && font != 0 {
            SendMessageW(h, 0x0030, font as usize, 0);
        }
        h
    }
}

#[cfg(windows)]
fn label(hwnd: isize, x: i32, y: i32, text: &str, id: i32) {
    create_child(hwnd, "STATIC", text, x, y, 460, 20, id, 0x5000_0000);
}
#[cfg(windows)]
fn edit(hwnd: isize, x: i32, y: i32, w: i32, text: &str, id: i32) {
    create_child(hwnd, "EDIT", text, x, y, w, 24, id, 0x5081_0080 | WS_TABSTOP);
}
#[cfg(windows)]
fn number(hwnd: isize, x: i32, y: i32, w: i32, value: u32, max: i32, id: i32, spin_id: i32) {
    create_child(
        hwnd,
        "EDIT",
        &value.to_string(),
        x,
        y,
        w,
        24,
        id,
        0x5081_2080 | WS_TABSTOP,
    );
    let spin = create_child(hwnd, "msctls_updown32", "", 0, 0, 0, 0, spin_id, 0x5000_0036);
    unsafe {
        SendMessageW(spin, UDM_SETRANGE32, 0, max as isize);
        SendMessageW(spin, UDM_SETPOS32, 0, value as isize);
    }
}
#[cfg(windows)]
fn button(hwnd: isize, x: i32, y: i32, w: i32, text: &str, id: i32) {
    create_child(hwnd, "BUTTON", text, x, y, w, 26, id, 0x5000_0000 | WS_TABSTOP);
}
#[cfg(windows)]
fn check(hwnd: isize, x: i32, y: i32, w: i32, text: &str, id: i32, on: bool) {
    let h = create_child(hwnd, "BUTTON", text, x, y, w, 24, id, 0x5000_0003 | WS_TABSTOP);
    unsafe {
        SendMessageW(h, BM_SETCHECK, if on { 1 } else { 0 }, 0);
    }
}
#[cfg(windows)]
fn combo(hwnd: isize, x: i32, y: i32, w: i32, id: i32) {
    create_child(hwnd, "COMBOBOX", "", x, y, w, 180, id, 0x5021_0042 | WS_TABSTOP);
}
#[cfg(windows)]
fn group(hwnd: isize, x: i32, y: i32, w: i32, h: i32, text: &str, id: i32) {
    create_child(hwnd, "BUTTON", text, x, y, w, h, id, 0x5000_0007);
}

#[cfg(windows)]
fn create_tooltip(hwnd: isize) {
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
    }
    let class = wide("tooltips_class32");
    unsafe {
        let tip = CreateWindowExW(
            0x0000_0008,
            class.as_ptr(),
            std::ptr::null(),
            0x8000_0001,
            i32::MIN,
            i32::MIN,
            i32::MIN,
            i32::MIN,
            hwnd,
            0,
            0,
            0,
        );
        SendMessageW(tip, TTM_SETMAXTIPWIDTH, 0, sc(420) as isize);
        TOOLTIP.store(tip, Ordering::Relaxed);
    }
}

#[cfg(windows)]
fn add_tooltip(parent: isize, ctrl: isize, text: &str) {
    #[repr(C)]
    struct TOOLINFOW {
        cb_size: u32,
        u_flags: u32,
        hwnd: isize,
        u_id: usize,
        rect: [i32; 4],
        hinst: isize,
        lpsz_text: *mut u16,
        l_param: isize,
        lp_reserved: isize,
    }
    let tip = TOOLTIP.load(Ordering::Relaxed);
    if tip == 0 {
        return;
    }
    let mut buf = wide(text);
    let info = TOOLINFOW {
        cb_size: std::mem::size_of::<TOOLINFOW>() as u32,
        u_flags: 0x01 | 0x10,
        hwnd: parent,
        u_id: ctrl as usize,
        rect: [0; 4],
        hinst: 0,
        lpsz_text: buf.as_mut_ptr(),
        l_param: 0,
        lp_reserved: 0,
    };
    unsafe {
        SendMessageW(tip, TTM_ADDTOOLW, 0, &info as *const _ as isize);
    }
}

#[cfg(windows)]
fn insert_tab(tab: isize, index: i32, text: &str) {
    #[repr(C)]
    struct TCITEMW {
        mask: u32,
        dw_state: u32,
        dw_state_mask: u32,
        psz_text: *mut u16,
        cch_text_max: i32,
        i_image: i32,
        l_param: isize,
    }
    let mut buf = wide(text);
    let item = TCITEMW {
        mask: 1,
        dw_state: 0,
        dw_state_mask: 0,
        psz_text: buf.as_mut_ptr(),
        cch_text_max: buf.len() as i32,
        i_image: 0,
        l_param: 0,
    };
    unsafe {
        SendMessageW(tab, TCM_INSERTITEMW, index as usize, &item as *const _ as isize);
    }
}

#[cfg(windows)]
fn current_tab(hwnd: isize) -> i32 {
    unsafe { SendMessageW(GetDlgItem(hwnd, IDC_TAB), TCM_GETCURSEL, 0, 0) as i32 }
}

#[cfg(windows)]
fn show_id(hwnd: isize, id: i32, cmd: i32) {
    if id == 0 {
        return;
    }
    unsafe {
        let h = GetDlgItem(hwnd, id);
        if h != 0 {
            ShowWindow(h, cmd);
        }
    }
}

#[cfg(windows)]
fn set_status(hwnd: isize, text: &str) {
    set_text_hwnd(unsafe { GetDlgItem(hwnd, IDC_STATUS) }, text);
}

#[cfg(windows)]
fn set_text(hwnd: isize, id: i32, text: &str) {
    set_text_hwnd(unsafe { GetDlgItem(hwnd, id) }, text);
}

#[cfg(windows)]
fn set_text_hwnd(h: isize, text: &str) {
    if h != 0 {
        let w = wide(text);
        unsafe {
            SendMessageW(h, WM_SETTEXT, 0, w.as_ptr() as isize);
        }
    }
}

#[cfg(windows)]
fn get_text(hwnd: isize, id: i32) -> String {
    unsafe {
        let h = GetDlgItem(hwnd, id);
        if h == 0 {
            return String::new();
        }
        let len = SendMessageW(h, WM_GETTEXTLENGTH, 0, 0) as usize;
        let mut buf = vec![0u16; len + 2];
        SendMessageW(h, WM_GETTEXT, buf.len(), buf.as_mut_ptr() as isize);
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }
}

#[cfg(windows)]
fn checked(hwnd: isize, id: i32) -> bool {
    unsafe { SendMessageW(GetDlgItem(hwnd, id), BM_GETCHECK, 0, 0) == 1 }
}

#[cfg(windows)]
fn fill_passwords(hwnd: isize) {
    let show = checked(hwnd, 121);
    let query = get_text(hwnd, 122);
    let items = STATE
        .lock()
        .unwrap()
        .as_ref()
        .map(|state| {
            crate::passwords::filter_passwords(&state.passwords, &query)
                .into_iter()
                .map(|i| {
                    let raw = &state.passwords[i];
                    if show {
                        raw.clone()
                    } else {
                        crate::passwords::mask_password(raw)
                    }
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    fill_combo(hwnd, 108, &items);
}

#[cfg(windows)]
fn password_index(hwnd: isize) -> Option<usize> {
    let sel = combo_sel(hwnd, 108);
    if sel < 0 {
        return None;
    }
    let query = get_text(hwnd, 122);
    STATE.lock().unwrap().as_ref().and_then(|state| {
        crate::passwords::filter_passwords(&state.passwords, &query)
            .get(sel as usize)
            .copied()
    })
}

#[cfg(windows)]
fn password_add(hwnd: isize) {
    let typed = get_text(hwnd, 108).trim().to_string();
    let typed = if typed.is_empty() || typed.chars().all(|c| c == '•') {
        get_text(hwnd, 122).trim().to_string()
    } else {
        typed
    };
    if typed.is_empty() {
        set_status(hwnd, "请先输入要增加的密码");
        return;
    }
    if let Some(state) = STATE.lock().unwrap().as_mut() {
        if state.passwords.iter().any(|p| p == &typed) {
            set_status(hwnd, "已存在，未重复添加");
            return;
        }
        state.passwords.push(typed);
    }
    fill_passwords(hwnd);
    mark_dirty(hwnd);
    set_status(hwnd, "已增加密码，点“应用”保存");
}

#[cfg(windows)]
fn password_del(hwnd: isize) {
    let Some(idx) = password_index(hwnd) else {
        set_status(hwnd, "请先选择要删除的密码");
        return;
    };
    if let Some(state) = STATE.lock().unwrap().as_mut() {
        crate::passwords::remove_passwords(&mut state.passwords, &[idx]);
    }
    fill_passwords(hwnd);
    mark_dirty(hwnd);
    set_status(hwnd, "已删除密码，点“应用”保存");
}

#[cfg(windows)]
fn password_move(hwnd: isize, delta: isize) {
    let Some(idx) = password_index(hwnd) else {
        set_status(hwnd, "请先选择要调整的密码");
        return;
    };
    if let Some(state) = STATE.lock().unwrap().as_mut() {
        crate::passwords::move_password(&mut state.passwords, idx, delta);
    }
    fill_passwords(hwnd);
    mark_dirty(hwnd);
}

#[cfg(windows)]
fn restore_defaults_ui(hwnd: isize) {
    if let Some(state) = STATE.lock().unwrap().as_mut() {
        state.cfg = crate::ini::restore_defaults(&state.cfg);
        state.passwords = state.cfg.passwords.clone();
    }
    mark_dirty(hwnd);
    set_status(hwnd, "已恢复默认选项，密码库和路径已保留。点“应用”保存，或重载窗口查看全部控件");
}

#[cfg(windows)]
fn import_old_config(hwnd: isize) {
    let Some(path) = pick_file(hwnd, "*.ini") else {
        return;
    };
    let Some(dir) = path.parent() else {
        return;
    };
    let imported = load_config(dir);
    if let Some(state) = STATE.lock().unwrap().as_mut() {
        state.cfg = imported.clone();
        state.passwords = imported.passwords.clone();
        state.exclude_ext = imported.exclude_ext.clone();
        state.exclude_name = imported.exclude_name.clone();
        state.delete_exp = imported.delete_exp.clone();
        state.ext = imported.extensions.clone();
        state.ext_exp = imported.extension_regex.clone();
        state.ext_for_open = imported.ext_for_open.clone();
    }
    fill_passwords(hwnd);
    mark_dirty(hwnd);
    set_status(hwnd, "已导入旧配置，点“应用”保存");
}

#[cfg(windows)]
fn fill_combo(hwnd: isize, id: i32, items: &[String]) {
    unsafe {
        let h = GetDlgItem(hwnd, id);
        SendMessageW(h, CB_RESETCONTENT, 0, 0);
        for item in items {
            let w = wide(item);
            SendMessageW(h, CB_ADDSTRING, 0, w.as_ptr() as isize);
        }
        let cue = if items.is_empty() {
            "暂无，输入后点“增加”".to_string()
        } else {
            format!("共 {} 项，点右侧箭头查看", items.len())
        };
        let cue_w = wide(&cue);
        SendMessageW(h, CB_SETCUEBANNER, 0, cue_w.as_ptr() as isize);
    }
}

#[cfg(windows)]
fn combo_sel(hwnd: isize, id: i32) -> i32 {
    unsafe { SendMessageW(GetDlgItem(hwnd, id), CB_GETCURSEL, 0, 0) as i32 }
}

#[cfg(windows)]
fn dropped_files(hdrop: usize) -> Vec<PathBuf> {
    #[link(name = "shell32")]
    extern "system" {
        fn DragQueryFileW(hdrop: usize, index: u32, buf: *mut u16, len: u32) -> u32;
        fn DragFinish(hdrop: usize);
    }
    let mut files = Vec::new();
    unsafe {
        let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
        for i in 0..count {
            let mut buf = vec![0u16; 1024];
            let n = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32);
            if n > 0 {
                files.push(PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])));
            }
        }
        DragFinish(hdrop);
    }
    files
}

#[cfg(windows)]
fn pick_file(owner: isize, filter: &str) -> Option<PathBuf> {
    pick_dialog(owner, filter)
}

#[cfg(windows)]
fn pick_folder(owner: isize) -> Option<PathBuf> {
    #[repr(C)]
    struct BROWSEINFOW {
        hwnd_owner: isize,
        pidl_root: isize,
        psz_display_name: *mut u16,
        lpsz_title: *const u16,
        ul_flags: u32,
        lpfn: isize,
        l_param: isize,
        i_image: i32,
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHBrowseForFolderW(bi: *const BROWSEINFOW) -> isize;
        fn SHGetPathFromIDListW(pidl: isize, path: *mut u16) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(pv: isize);
        fn CoInitializeEx(reserved: isize, flags: u32) -> i32;
    }
    let mut name = vec![0u16; 260];
    let title = wide("选择文件夹");
    let info = BROWSEINFOW {
        hwnd_owner: owner,
        pidl_root: 0,
        psz_display_name: name.as_mut_ptr(),
        lpsz_title: title.as_ptr(),
        ul_flags: 0x0001 | 0x0040,
        lpfn: 0,
        l_param: 0,
        i_image: 0,
    };
    unsafe {
        CoInitializeEx(0, 0x2);
        let pidl = SHBrowseForFolderW(&info);
        if pidl == 0 {
            return None;
        }
        let mut path = vec![0u16; 1024];
        let ok = SHGetPathFromIDListW(pidl, path.as_mut_ptr());
        CoTaskMemFree(pidl);
        if ok == 0 {
            return None;
        }
        let end = path.iter().position(|c| *c == 0).unwrap_or(path.len());
        Some(PathBuf::from(String::from_utf16_lossy(&path[..end])))
    }
}

#[cfg(windows)]
fn pick_dialog(owner: isize, filter: &str) -> Option<PathBuf> {
    #[repr(C)]
    struct OPENFILENAMEW {
        l_struct_size: u32,
        hwnd_owner: isize,
        h_instance: isize,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: isize,
        lp_template_name: *const u16,
        pv_reserved: isize,
        dw_reserved: u32,
        flags_ex: u32,
    }
    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(ofn: *mut OPENFILENAMEW) -> i32;
    }
    let mut file = vec![0u16; 1024];
    let filter_w = wide_multi(&["文件", filter, "所有文件", "*.*"]);
    let mut ofn = OPENFILENAMEW {
        l_struct_size: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwnd_owner: owner,
        h_instance: 0,
        lpstr_filter: filter_w.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: file.as_mut_ptr(),
        n_max_file: file.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: std::ptr::null(),
        flags: 0x0008_0000 | 0x0000_1000 | 0x0000_0800,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: std::ptr::null(),
        l_cust_data: 0,
        lpfn_hook: 0,
        lp_template_name: std::ptr::null(),
        pv_reserved: 0,
        dw_reserved: 0,
        flags_ex: 0,
    };
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return None;
    }
    let end = file.iter().position(|c| *c == 0).unwrap_or(file.len());
    Some(PathBuf::from(String::from_utf16_lossy(&file[..end])))
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn SendMessageW(hwnd: isize, msg: u32, w: usize, l: isize) -> isize;
    fn GetDlgItem(hwnd: isize, id: i32) -> isize;
    fn GetDlgCtrlID(hwnd: isize) -> i32;
    fn GetFocus() -> isize;
    fn GetParent(hwnd: isize) -> isize;
    fn GetWindow(hwnd: isize, cmd: u32) -> isize;
    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    fn EnableWindow(hwnd: isize, enable: i32) -> i32;
    fn SetWindowTextW(hwnd: isize, text: *const u16) -> i32;
    fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, flags: u32) -> i32;
    fn DestroyWindow(hwnd: isize) -> i32;
    fn FindWindowW(class: *const u16, title: *const u16) -> isize;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn GetKeyState(key: i32) -> i16;
    fn PostMessageW(hwnd: isize, msg: u32, w: usize, l: isize) -> i32;
    fn GetWindowRect(hwnd: isize, rect: *mut [i32; 4]) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn SetTimer(hwnd: isize, id: usize, ms: u32, func: isize) -> usize;
    fn KillTimer(hwnd: isize, id: usize) -> i32;
}

#[cfg(windows)]
#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        hkey: isize,
        sub_key: *const u16,
        value: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut u8,
        size: *mut u32,
    ) -> i32;
    fn RegSetKeyValueW(
        hkey: isize,
        sub_key: *const u16,
        value: *const u16,
        kind: u32,
        data: *const u8,
        size: u32,
    ) -> i32;
}

#[cfg(windows)]
fn create_font() {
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
    let face = wide("Microsoft YaHei UI");
    unsafe {
        let font = CreateFontW(-sc(14), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        FONT.store(font, Ordering::Relaxed);
    }
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(windows)]
fn wide_multi(parts: &[&str]) -> Vec<u16> {
    let mut out = Vec::new();
    for part in parts {
        out.extend(std::ffi::OsStr::new(part).encode_wide());
        out.push(0);
    }
    out.push(0);
    out
}
