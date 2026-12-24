use crate::ini::Config;
use regex::Regex;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn redact(text: &str) -> String {
    let mut out = text.replace(r"\\?\", "");
    if let Ok(re) = Regex::new(r#"(?i)(-p)("[^"]*"|[^\s"]+)"#) {
        out = re.replace_all(&out, "${1}***").into_owned();
    }
    out
}

pub fn write_op(app_dir: &Path, cfg: &Config, level: u32, message: &str) {
    if cfg.log_level == 0 || level > cfg.log_level {
        return;
    }
    let kind = match level {
        1 => "删除",
        2 => "重命名",
        3 => "命令行错误",
        4 => "命令行正确",
        _ => "其他",
    };
    let line = format!("[{kind}] [{}]\n{}\n", stamp(), redact(message));
    let _ = append(&app_dir.join("log.txt"), &line);
}

pub fn write_cmd(app_dir: &Path, cfg: &Config, command: &str, output: &str) {
    if !cfg.cmd_log {
        return;
    }
    let line = format!("\n#####\n{}\n{}\n", redact(command), redact(output));
    let _ = append(&app_dir.join("cmdLog.txt"), &line);
}

pub fn write_diag(app_dir: &Path, message: &str) {
    let path = app_dir.join("SmartZip-diagnostics.log");
    rotate_if_needed(&path);
    let line = format!("[{}] {}\n", stamp(), redact(message));
    let _ = append(&path, &line);
}

fn stamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

fn append(path: &Path, text: &str) -> std::io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(text.as_bytes())
}

fn rotate_if_needed(path: &Path) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    if meta.len() < 1_048_576 {
        return;
    }
    let _ = fs::remove_file(path.with_extension("log.2"));
    let one = path.with_file_name("SmartZip-diagnostics.log.1");
    let two = path.with_file_name("SmartZip-diagnostics.log.2");
    if one.exists() {
        let _ = fs::rename(&one, &two);
    }
    let _ = fs::rename(path, one);
}
