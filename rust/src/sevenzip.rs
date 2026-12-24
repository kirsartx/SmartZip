use std::path::{Path, PathBuf};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug)]
pub struct SevenZip {
    pub dir: PathBuf,
    pub exe: PathBuf,
    pub fm: PathBuf,
}

#[derive(Clone, Debug)]
pub struct CmdOutput {
    pub code: i32,
    pub text: String,
    pub cancelled: bool,
}

pub fn parse_percent(chunk: &str) -> Option<u32> {
    let bytes = chunk.as_bytes();
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        if bytes[i] == b'%' {
            let mut start = i;
            while start > 0 && bytes[start - 1].is_ascii_digit() {
                start -= 1;
            }
            if start < i {
                if let Ok(v) = chunk[start..i].parse::<u32>() {
                    if v <= 100 {
                        return Some(v);
                    }
                }
            }
        }
    }
    None
}

impl SevenZip {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            exe: dir.join("7z.exe"),
            fm: dir.join("7zFM.exe"),
        }
    }

    pub fn run(&self, args: &[String]) -> CmdOutput {
        let mut cmd = Command::new(&self.exe);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        match cmd.output() {
            Ok(out) => {
                let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                if !out.stderr.is_empty() {
                    if !text.is_empty() && !text.ends_with('\n') {
                        text.push('\n');
                    }
                    text.push_str(&String::from_utf8_lossy(&out.stderr));
                }
                CmdOutput {
                    code: out.status.code().unwrap_or(-1),
                    text,
                    cancelled: false,
                }
            }
            Err(err) => CmdOutput {
                code: -1,
                text: err.to_string(),
                cancelled: false,
            },
        }
    }

    pub fn extract(
        &self,
        archive: &Path,
        dest: &Path,
        password: &str,
        codepage: Option<&str>,
        exclude: &[String],
    ) -> CmdOutput {
        self.run(&extract_args(archive, dest, password, codepage, exclude, false))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn extract_streaming(
        &self,
        archive: &Path,
        dest: &Path,
        password: &str,
        codepage: Option<&str>,
        exclude: &[String],
        cancel: &AtomicBool,
        percent: &AtomicU32,
    ) -> CmdOutput {
        if cancel.load(Ordering::Relaxed) {
            return CmdOutput { code: 255, text: String::new(), cancelled: true };
        }
        let mut cmd = Command::new(&self.exe);
        cmd.args(extract_args(archive, dest, password, codepage, exclude, true))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => return CmdOutput { code: -1, text: err.to_string(), cancelled: false },
        };
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let mut stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        let tx_err = tx.clone();
        let out_reader = thread::spawn(move || {
            let mut buf = [0u8; 8192];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let err_reader = thread::spawn(move || {
            let mut all = Vec::new();
            let _ = stderr.read_to_end(&mut all);
            let _ = tx_err.send(all);
        });
        let mut collected: Vec<u8> = Vec::new();
        let mut cancelled = false;
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(chunk) => {
                    let start = collected.len().saturating_sub(64);
                    collected.extend_from_slice(&chunk);
                    if let Some(p) = parse_percent(&String::from_utf8_lossy(&collected[start..])) {
                        percent.store(p, Ordering::Relaxed);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if !cancelled && cancel.load(Ordering::Relaxed) {
                cancelled = true;
                let _ = child.kill();
            }
        }
        let _ = out_reader.join();
        let _ = err_reader.join();
        let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
        let text = String::from_utf8_lossy(&collected).replace('\u{8}', "");
        CmdOutput {
            code: if cancelled { 255 } else { code },
            text,
            cancelled,
        }
    }

    pub fn list(&self, archive: &Path) -> CmdOutput {
        self.run(&[
            "l".into(),
            "-sccUTF-8".into(),
            "-bso1".into(),
            "-bse1".into(),
            "-bsp0".into(),
            "-p".into(),
            archive.display().to_string(),
        ])
    }

    pub fn smallest_listed_file(listing: &str) -> Option<String> {
        parse_slt_files(listing)
            .into_iter()
            .min_by_key(|(_, size)| *size)
            .map(|(name, _)| name)
    }

    pub fn listed_unpacked_size(listing: &str) -> Option<u64> {
        let files = parse_slt_files(listing);
        if files.is_empty() {
            None
        } else {
            Some(files.iter().map(|(_, size)| *size).sum())
        }
    }

    pub fn list_slt(&self, archive: &Path) -> CmdOutput {
        self.run(&[
            "l".into(),
            "-slt".into(),
            "-sccUTF-8".into(),
            "-bso1".into(),
            "-bse1".into(),
            "-bsp0".into(),
            "-p".into(),
            archive.display().to_string(),
        ])
    }

    pub fn test_archive(&self, archive: &Path, password: &str) -> CmdOutput {
        self.run(&[
            "t".into(),
            "-sccUTF-8".into(),
            "-bso1".into(),
            "-bse1".into(),
            "-bsp0".into(),
            if password.is_empty() {
                "-p".into()
            } else {
                format!("-p{password}")
            },
            archive.display().to_string(),
        ])
    }

    pub fn extract_named(&self, archive: &Path, dest: &Path, password: &str, name: &str) -> CmdOutput {
        self.run(&[
            "e".into(),
            "-y".into(),
            format!("-o{}", dest.display()),
            "-sccUTF-8".into(),
            "-bso1".into(),
            "-bse1".into(),
            "-bsp0".into(),
            if password.is_empty() {
                "-p".into()
            } else {
                format!("-p{password}")
            },
            archive.display().to_string(),
            name.to_string(),
        ])
    }

    pub fn add(&self, archive: &Path, inputs: &[PathBuf], extra: &[String]) -> CmdOutput {
        self.add_streaming(archive, inputs, extra, None, None)
    }

    pub fn add_streaming(
        &self,
        archive: &Path,
        inputs: &[PathBuf],
        extra: &[String],
        cancel: Option<&AtomicBool>,
        percent: Option<&AtomicU32>,
    ) -> CmdOutput {
        let mut args = vec!["a".into(), "-y".into(), "-bsp1".into(), archive.display().to_string()];
        args.extend(extra.iter().cloned());
        for input in inputs {
            args.push(input.display().to_string());
        }
        match (cancel, percent) {
            (Some(cancel), Some(percent)) => self.run_streaming(&args, cancel, percent),
            _ => self.run(&args),
        }
    }

    fn run_streaming(&self, args: &[String], cancel: &AtomicBool, percent: &AtomicU32) -> CmdOutput {
        if cancel.load(Ordering::Relaxed) {
            return CmdOutput { code: 255, text: String::new(), cancelled: true };
        }
        let mut cmd = Command::new(&self.exe);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => return CmdOutput { code: -1, text: err.to_string(), cancelled: false },
        };
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let mut stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        let tx_err = tx.clone();
        let out_reader = thread::spawn(move || {
            let mut buf = [0u8; 8192];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let err_reader = thread::spawn(move || {
            let mut all = Vec::new();
            let _ = stderr.read_to_end(&mut all);
            let _ = tx_err.send(all);
        });
        let mut collected: Vec<u8> = Vec::new();
        let mut cancelled = false;
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(chunk) => {
                    let start = collected.len().saturating_sub(64);
                    collected.extend_from_slice(&chunk);
                    if let Some(p) = parse_percent(&String::from_utf8_lossy(&collected[start..])) {
                        percent.store(p, Ordering::Relaxed);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if !cancelled && cancel.load(Ordering::Relaxed) {
                cancelled = true;
                let _ = child.kill();
            }
        }
        let _ = out_reader.join();
        let _ = err_reader.join();
        let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
        let text = String::from_utf8_lossy(&collected).replace('\u{8}', "");
        CmdOutput {
            code: if cancelled { 255 } else { code },
            text,
            cancelled,
        }
    }
}

fn parse_slt_files(listing: &str) -> Vec<(String, u64)> {
    let body = listing.split("----------").nth(1).unwrap_or(listing);
    let mut files = Vec::new();
    let mut path = None;
    let mut size = None;
    let mut is_dir = false;
    let flush = |path: &mut Option<String>, size: &mut Option<u64>, is_dir: &mut bool, files: &mut Vec<(String, u64)>| {
        if let (Some(name), Some(bytes)) = (path.take(), size.take()) {
            if !*is_dir && !name.is_empty() {
                files.push((name, bytes));
            }
        }
        *is_dir = false;
    };
    for line in body.lines() {
        if let Some(value) = line.strip_prefix("Path = ") {
            flush(&mut path, &mut size, &mut is_dir, &mut files);
            path = Some(value.to_string());
        } else if let Some(value) = line.strip_prefix("Size = ") {
            size = value.parse().ok();
        } else if let Some(value) = line.strip_prefix("Attributes = ") {
            is_dir = value.contains('D');
        } else if line.trim().is_empty() {
            flush(&mut path, &mut size, &mut is_dir, &mut files);
        }
    }
    flush(&mut path, &mut size, &mut is_dir, &mut files);
    files
}

fn extract_args(
    archive: &Path,
    dest: &Path,
    password: &str,
    codepage: Option<&str>,
    exclude: &[String],
    progress: bool,
) -> Vec<String> {
    let mut args = vec![
        "x".into(),
        "-y".into(),
        "-aou".into(),
        format!("-o{}", dest.display()),
        "-sccUTF-8".into(),
        "-bso1".into(),
        "-bse1".into(),
        if progress { "-bsp1".into() } else { "-bsp0".into() },
        if password.is_empty() {
            "-p".into()
        } else {
            format!("-p{password}")
        },
    ];
    if let Some(cp) = codepage {
        args.push(format!("-mcp={cp}"));
    }
    for item in exclude {
        args.push(item.clone());
    }
    args.push(archive.display().to_string());
    args
}

#[cfg(test)]
mod progress_tests {
    use super::*;

    #[test]
    fn parses_last_percent_from_backspaced_progress() {
        let chunk = "  3% - big.bin\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8} 45% - big.bin";
        assert_eq!(parse_percent(chunk), Some(45));
        assert_eq!(parse_percent("100%"), Some(100));
        assert_eq!(parse_percent("Extracting archive: a.7z"), None);
    }

    #[test]
    fn picks_smallest_file_from_slt_listing() {
        let listing = "\
Path = pack.zip\n\
----------\n\
Path = big.bin\n\
Size = 9000\n\
Attributes = A\n\
\n\
Path = tiny.txt\n\
Size = 3\n\
Attributes = A\n\
\n\
Path = folder\n\
Size = 0\n\
Attributes = D\n\
";
        assert_eq!(SevenZip::smallest_listed_file(listing).as_deref(), Some("tiny.txt"));
        assert_eq!(SevenZip::listed_unpacked_size(listing), Some(9003));
    }
}
