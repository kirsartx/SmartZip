#![windows_subsystem = "windows"]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

// Explorer starts one process per selected file for "%1" verbs. All processes of one
// selection write their path into a spool directory; whoever owns the mutex waits for
// the burst to settle and forwards every path to a single SmartZip run.
fn main() -> ExitCode {
    let mut args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        return ExitCode::from(2);
    }
    let action = args.remove(0);
    if args.is_empty() {
        return ExitCode::from(2);
    }
    let app_dir = env::var_os("SMARTZIP_DIR")
        .map(PathBuf::from)
        .or_else(|| env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())))
        .unwrap_or_else(|| PathBuf::from("."));
    let spool_root = env::var_os("SMARTZIP_CTX_SPOOL")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join("SmartZipCtx"));
    let spool = spool_root.join(sanitize(&action));
    if fs::create_dir_all(&spool).is_err() {
        return run_smartzip(&app_dir, &action, &args);
    }

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let own = spool.join(format!("{nanos:024}-{}.path", std::process::id()));
    if fs::write(&own, args.join("\n")).is_err() {
        return run_smartzip(&app_dir, &action, &args);
    }

    let mutex = Mutex::new(&format!("Local\\SmartZipCtx-{}", fnv(&spool.to_string_lossy())));
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if !own.exists() {
            return ExitCode::SUCCESS;
        }
        if mutex.try_lock() {
            break;
        }
        if Instant::now() > deadline {
            let _ = fs::remove_file(&own);
            return run_smartzip(&app_dir, &action, &args);
        }
        sleep(Duration::from_millis(50));
    }

    let mut last_count = 0;
    let mut stable = 0;
    while stable < 3 {
        sleep(Duration::from_millis(120));
        let count = spool_files(&spool).len();
        if count == last_count {
            stable += 1;
        } else {
            stable = 0;
            last_count = count;
        }
    }
    let mut paths = Vec::new();
    for file in spool_files(&spool) {
        if let Ok(text) = fs::read_to_string(&file) {
            for line in text.lines().filter(|l| !l.trim().is_empty()) {
                if !paths.iter().any(|p: &String| p == line) {
                    paths.push(line.to_string());
                }
            }
        }
        let _ = fs::remove_file(&file);
    }
    mutex.unlock();

    if env::var("SMARTZIP_NO_GUI").ok().as_deref() == Some("1") {
        println!("forwarded {}", paths.len());
    }
    run_smartzip(&app_dir, &action, &paths)
}

fn run_smartzip(app_dir: &Path, action: &str, files: &[String]) -> ExitCode {
    let mut cmd = Command::new(app_dir.join("SmartZip.exe"));
    cmd.arg(action);
    for f in files {
        cmd.arg(f);
    }
    cmd.env("SMARTZIP_DIR", app_dir);
    match cmd.status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::from(1),
        Err(_) => ExitCode::from(2),
    }
}

fn spool_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map(|it| {
            it.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().map(|e| e == "path").unwrap_or(false))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

fn sanitize(action: &str) -> String {
    action.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

fn fnv(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.to_lowercase().bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

struct Mutex {
    #[cfg(windows)]
    handle: isize,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attrs: isize, owner: i32, name: *const u16) -> isize;
    fn WaitForSingleObject(handle: isize, ms: u32) -> u32;
    fn ReleaseMutex(handle: isize) -> i32;
}

impl Mutex {
    fn new(name: &str) -> Self {
        #[cfg(windows)]
        {
            let w: Vec<u16> = std::ffi::OsStr::new(name).encode_wide().chain(Some(0)).collect();
            Mutex {
                handle: unsafe { CreateMutexW(0, 0, w.as_ptr()) },
            }
        }
        #[cfg(not(windows))]
        {
            let _ = name;
            Mutex {}
        }
    }

    fn try_lock(&self) -> bool {
        #[cfg(windows)]
        {
            // WAIT_OBJECT_0 or WAIT_ABANDONED both grant ownership.
            let rc = unsafe { WaitForSingleObject(self.handle, 0) };
            rc == 0 || rc == 0x80
        }
        #[cfg(not(windows))]
        {
            true
        }
    }

    fn unlock(&self) {
        #[cfg(windows)]
        unsafe {
            ReleaseMutex(self.handle);
        }
    }
}
