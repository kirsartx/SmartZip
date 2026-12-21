use crate::classify::{classify, describe_failure, looks_like_password_failure, Status};
use crate::ini::{load_config, resolve_zip_dir, save_password_state, Config};
use crate::passwords;
use crate::place::{dir_has_entries, isolate_partial, place_output, unique_path, unique_temp_dir};
use crate::postprocess::apply_rules;
use crate::sevenzip::SevenZip;
use crate::sfxv::prepare_sfxv;
use crate::shell::{no_gui, open_path, recycle};
use crate::volume::detect_volume_group;
use regex::Regex;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct PasswordAnswer {
    pub password: String,
    pub remember: bool,
}

pub type AskPassword = fn(&Path, bool) -> Option<PasswordAnswer>;

#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub cancel: Arc<AtomicBool>,
    pub percent: Arc<AtomicU32>,
    pub label: Arc<Mutex<String>>,
}

#[derive(Clone, Debug, Default)]
pub struct ExtractOptions {
    pub app_dir: PathBuf,
    pub codepage: Option<String>,
    pub clipboard: Option<String>,
    pub ask_password: Option<AskPassword>,
    pub progress: Option<Progress>,
}

const WARNING_PREFIX: &str = "警告：";

#[derive(Clone, Debug)]
pub struct ExtractReport {
    pub ok: bool,
    pub messages: Vec<String>,
}

struct Ctx<'a> {
    seven: SevenZip,
    cfg: Config,
    app_dir: &'a Path,
    codepage: Option<&'a str>,
    clipboard: Option<&'a str>,
    ask: Option<AskPassword>,
    progress: Option<Progress>,
    seen_volumes: HashSet<String>,
    warnings: Vec<String>,
}

impl Ctx<'_> {
    fn run_extract(&self, archive: &Path, dest: &Path, password: &str, exclude: &[String]) -> crate::sevenzip::CmdOutput {
        match &self.progress {
            Some(p) => {
                p.percent.store(0, Ordering::Relaxed);
                self.seven
                    .extract_streaming(archive, dest, password, self.codepage, exclude, &p.cancel, &p.percent)
            }
            None => self.seven.extract(archive, dest, password, self.codepage, exclude),
        }
    }

    fn cancelled(&self) -> bool {
        self.progress
            .as_ref()
            .map(|p| p.cancel.load(Ordering::Relaxed))
            .unwrap_or(false)
    }
}

pub fn extract_paths(paths: &[PathBuf], options: &ExtractOptions) -> ExtractReport {
    extract_paths_with_progress(paths, options, |_, _, _| {})
}

pub fn extract_paths_with_progress(
    paths: &[PathBuf],
    options: &ExtractOptions,
    mut progress: impl FnMut(usize, usize, &Path),
) -> ExtractReport {
    let cfg = load_config(&options.app_dir);
    let Some(zip_dir) = resolve_zip_dir(&cfg, &options.app_dir) else {
        return ExtractReport {
            ok: false,
            messages: vec!["没有找到 7-Zip，请在设置的“7-zip路径”里指定".into()],
        };
    };
    let open_output = cfg.open_output_dir;
    let mut ctx = Ctx {
        seven: SevenZip::new(&zip_dir),
        cfg,
        app_dir: &options.app_dir,
        codepage: options.codepage.as_deref(),
        clipboard: options.clipboard.as_deref(),
        ask: if paths.len() == 1 { options.ask_password } else { None },
        progress: options.progress.clone(),
        seen_volumes: HashSet::new(),
        warnings: Vec::new(),
    };
    let mut ok = true;
    let mut messages = Vec::new();
    let mut last_placed = None;
    for (index, path) in paths.iter().enumerate() {
        if ctx.cancelled() {
            ok = false;
            messages.push(format!("{}：已取消", display_name(path)));
            continue;
        }
        progress(index + 1, paths.len(), path);
        if let Some(p) = &ctx.progress {
            *p.label.lock().unwrap() = format!("{}/{}：{}", index + 1, paths.len(), display_name(path));
        }
        match extract_one(&mut ctx, path, false) {
            Ok(msg) => {
                if let Some((_, placed)) = msg.split_once(" -> ") {
                    last_placed = Some(PathBuf::from(placed));
                }
                messages.push(msg);
            }
            Err(err) => {
                ok = false;
                messages.push(err);
            }
        }
    }
    if ok && open_output {
        if let Some(placed) = last_placed {
            open_path(&placed);
        }
    }
    messages.extend(ctx.warnings.drain(..));
    ExtractReport { ok, messages }
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn fail_with_partial(temp: &Path, dest_dir: &Path, archive: &Path, reason: &str) -> String {
    let name = display_name(archive);
    if dir_has_entries(temp) {
        if let Ok(kept) = isolate_partial(temp, dest_dir, &stem(archive)) {
            return format!("{name}：{reason}，已把部分文件保留到「{}」", display_name(&kept));
        }
    }
    let _ = fs::remove_dir_all(temp);
    format!("{name}：{reason}")
}

fn reset_dir(dir: &Path) -> Result<(), String> {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).map_err(|e| e.to_string())
}

fn extract_one(ctx: &mut Ctx, path: &Path, nested: bool) -> Result<String, String> {
    let archive = fs::canonicalize(path).map_err(|_| format!("{}：找不到文件", display_name(path)))?;
    if !archive.is_file() {
        return Err(format!("{}：不是文件", display_name(&archive)));
    }

    let volume = detect_volume_group(&archive);
    if volume.is_volume {
        let key = volume.first_path.to_string_lossy().to_ascii_lowercase();
        if !ctx.seen_volumes.insert(key) {
            return Ok(format!("{} skipped duplicate volume", archive.display()));
        }
        if !volume.missing.is_empty() || !volume.first_path.is_file() {
            return Err(format!(
                "{}：缺少分卷 {}",
                display_name(&archive),
                volume.missing.join("、")
            ));
        }
    }
    let work_archive = if volume.is_volume {
        fs::canonicalize(&volume.first_path).unwrap_or(volume.first_path.clone())
    } else {
        archive.clone()
    };

    let dest_dir = work_archive
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let dest_dir = if !nested && !ctx.cfg.target_dir.is_empty() && Path::new(&ctx.cfg.target_dir).is_dir() {
        PathBuf::from(&ctx.cfg.target_dir)
    } else {
        dest_dir
    };

    let sfxv = prepare_sfxv(&work_archive).map_err(|e| format!("{}：{e}", display_name(&work_archive)))?;
    if let Some(prepared) = &sfxv {
        if !prepared.missing.is_empty() {
            return Err(format!(
                "{}：缺少分卷 {}",
                display_name(&work_archive),
                prepared.missing.join("、")
            ));
        }
    }
    let command_path = sfxv
        .as_ref()
        .map(|s| s.command_path.clone())
        .unwrap_or_else(|| work_archive.clone());

    let temp = unique_temp_dir(&dest_dir).map_err(|e| format!("{}：{e}", display_name(&work_archive)))?;
    let exclude = exclude_args(&ctx.cfg);
    let mut password_used = String::new();
    let mut remember = false;
    let mut last = ctx.run_extract(&command_path, &temp, "", &exclude);
    let mut status = classify(last.code, &last.text);
    if last.cancelled {
        let _ = fs::remove_dir_all(&temp);
        return Err(format!("{}：已取消", display_name(&work_archive)));
    }

    if status != Status::Ok && looks_like_password_failure(last.code, &last.text) {
        reset_dir(&temp)?;
        let folder = if ctx.cfg.add_dir_to_pass {
            work_archive
                .parent()
                .and_then(|d| d.file_name())
                .map(|n| n.to_string_lossy().into_owned())
        } else {
            None
        };
        let mut unlocked = false;
        for candidate in passwords::candidates(&ctx.cfg, ctx.clipboard, folder.as_deref()) {
            last = ctx.run_extract(&command_path, &temp, &candidate, &exclude);
            status = classify(last.code, &last.text);
            if last.cancelled {
                let _ = fs::remove_dir_all(&temp);
                return Err(format!("{}：已取消", display_name(&work_archive)));
            }
            if status == Status::Ok {
                password_used = candidate;
                unlocked = true;
                break;
            }
            reset_dir(&temp)?;
        }
        let mut cancelled = false;
        if !unlocked {
            if let Some(ask) = ctx.ask {
                let mut retry = false;
                for _ in 0..5 {
                    let Some(answer) = ask(&work_archive, retry) else {
                        cancelled = true;
                        break;
                    };
                    last = ctx.run_extract(&command_path, &temp, &answer.password, &exclude);
                    status = classify(last.code, &last.text);
                    if last.cancelled {
                        let _ = fs::remove_dir_all(&temp);
                        return Err(format!("{}：已取消", display_name(&work_archive)));
                    }
                    if status == Status::Ok {
                        password_used = answer.password;
                        remember = answer.remember;
                        unlocked = true;
                        break;
                    }
                    reset_dir(&temp)?;
                    retry = true;
                }
            }
        }
        if !unlocked {
            let reason = if cancelled { "已取消输入密码" } else { "密码错误或没有提供密码" };
            return Err(fail_with_partial(&temp, &dest_dir, &work_archive, reason));
        }
        passwords::record_success(&mut ctx.cfg, &password_used, remember);
        let _ = save_password_state(ctx.app_dir, &ctx.cfg);
    } else if status != Status::Ok && !(status == Status::Other && last.code == 1) {
        let reason = describe_failure(last.code, &last.text);
        return Err(fail_with_partial(&temp, &dest_dir, &work_archive, &reason));
    }
    let warned = last.code == 1 || last.text.to_ascii_lowercase().contains("archives with warnings");
    if let Some(p) = &ctx.progress {
        p.percent.store(100, Ordering::Relaxed);
    }

    let placed = place_output(&temp, &dest_dir, &stem(&work_archive))
        .map_err(|e| format!("{}：移动解压结果失败（{e}）", display_name(&work_archive)))?;
    apply_rules(&placed, &ctx.cfg);
    if ctx.cfg.nesting {
        unpack_nested(ctx, &placed)?;
    }
    if warned {
        ctx.warnings.push(format!(
            "{WARNING_PREFIX}{}：7-Zip 报告了警告（例如压缩包末尾有多余数据），文件已解压，源文件已保留",
            display_name(&work_archive)
        ));
    } else if nested {
        let _ = fs::remove_file(&archive);
    } else if !volume.is_volume
        && (ctx.cfg.del_source || (!password_used.is_empty() && ctx.cfg.del_when_has_pass))
    {
        if recycle(&work_archive).is_err() {
            let _ = std::fs::remove_file(&work_archive);
        }
    }
    Ok(format!("{} -> {}", work_archive.display(), placed.display()))
}

fn unpack_nested(ctx: &mut Ctx, placed: &Path) -> Result<(), String> {
    let mut stack = vec![placed.to_path_buf()];
    while let Some(current) = stack.pop() {
        if current.is_file() {
            if is_nested_candidate(&ctx.cfg, &current) {
                extract_one(ctx, &current, true)?;
            }
            continue;
        }
        if !ctx.cfg.nesting_multi && current != placed {
            continue;
        }
        let entries = fs::read_dir(&current).map_err(|e| e.to_string())?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if ctx.cfg.nesting_multi {
                    stack.push(path);
                }
            } else if is_nested_candidate(&ctx.cfg, &path) {
                extract_one(ctx, &path, true)?;
            }
        }
    }
    Ok(())
}

fn exclude_args(cfg: &Config) -> Vec<String> {
    let mut args = Vec::new();
    for ext in &cfg.exclude_ext {
        args.push(format!("-x!*.{ext}"));
    }
    for name in &cfg.exclude_name {
        args.push(format!("-x!*{name}*"));
    }
    if !args.is_empty() {
        args.push("-r".into());
    }
    args
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "archive".into())
}

pub fn is_nested_candidate(cfg: &Config, path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if cfg.extensions.iter().any(|e| e == &ext) {
        return true;
    }
    if cfg.extension_regex.iter().any(|pat| {
        Regex::new(&format!("(?i){pat}"))
            .map(|re| re.is_match(&ext))
            .unwrap_or(false)
    }) {
        return true;
    }
    is_photo_archive(path, &ext)
}

pub fn is_photo_archive(path: &Path, ext: &str) -> bool {
    if !matches!(ext, "png" | "jpg" | "jpeg") {
        return false;
    }
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    if bytes.len() < 4 {
        return false;
    }
    let sig = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
    matches!(sig, 0x0403_4B50 | 0x0605_4B50 | 0x0606_4B50)
        || (bytes.len() >= 6 && sig == 0xAFBC_7A37 && bytes[4] == 0x37 && bytes[5] == 0x7A)
        || (bytes.len() >= 7
            && sig == 0x2172_6152
            && bytes[4] == 0x1A
            && bytes[5] == 0x07
            && (bytes[6] == 0x00 || (bytes.len() >= 8 && bytes[6] == 0x01)))
}

pub fn compress_paths(paths: &[PathBuf], app_dir: &Path) -> ExtractReport {
    let cfg = load_config(app_dir);
    let Some(zip_dir) = resolve_zip_dir(&cfg, app_dir) else {
        return ExtractReport {
            ok: false,
            messages: vec!["7-Zip not found".into()],
        };
    };
    let seven = SevenZip::new(&zip_dir);
    let ext = crate::ini::archive_ext_from_args(&cfg.add_args);
    let extra = extra_add_args(&cfg.add_args);
    let all_dirs = !paths.is_empty() && paths.iter().all(|p| p.is_dir());
    let mut messages = Vec::new();
    if all_dirs {
        for dir in paths {
            let name = dir
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "archive".into());
            let dest = unique_path(&dir.parent().unwrap_or(Path::new(".")).join(format!("{name}{ext}")));
            let inputs = vec![dir.clone()];
            let out = seven.add(&dest, &inputs, &extra);
            if out.code != 0 {
                return ExtractReport {
                    ok: false,
                    messages: vec![out.text],
                };
            }
            messages.push(format!("{} -> {}", dir.display(), dest.display()));
        }
    } else if paths.len() == 1 {
        let src = &paths[0];
        let name = src
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "archive".into());
        let dest = unique_path(&src.parent().unwrap_or(Path::new(".")).join(format!("{name}{ext}")));
        let out = seven.add(&dest, &[src.clone()], &extra);
        if out.code != 0 {
            return ExtractReport {
                ok: false,
                messages: vec![out.text],
            };
        }
        messages.push(format!("{} -> {}", src.display(), dest.display()));
    } else {
        let parent = paths[0].parent().unwrap_or(Path::new("."));
        let name = parent
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "archive".into());
        let dest = unique_path(&parent.join(format!("{name}{ext}")));
        let out = seven.add(&dest, paths, &extra);
        if out.code != 0 {
            return ExtractReport {
                ok: false,
                messages: vec![out.text],
            };
        }
        messages.push(format!("batch -> {}", dest.display()));
    }
    ExtractReport { ok: true, messages }
}

pub fn open_paths(paths: &[PathBuf], app_dir: &Path) -> ExtractReport {
    let cfg = load_config(app_dir);
    let Some(zip_dir) = resolve_zip_dir(&cfg, app_dir) else {
        return ExtractReport {
            ok: false,
            messages: vec!["7-Zip not found".into()],
        };
    };
    let seven = SevenZip::new(&zip_dir);
    if paths.len() == 1 && paths[0].is_file() {
        let ext = paths[0]
            .extension()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let listed = seven.list(&paths[0]);
        let openable = cfg.extensions.iter().any(|e| e == &ext)
            || cfg.ext_for_open.iter().any(|e| e == &ext)
            || listed.code == 0;
        if openable {
            let line = format!("{} {}", seven.fm.display(), paths[0].display());
            if !no_gui() {
                let _ = std::process::Command::new(&seven.fm).arg(&paths[0]).spawn();
            }
            return ExtractReport {
                ok: true,
                messages: vec![line],
            };
        }
    }
    compress_paths_with(paths, app_dir, &cfg.open_add_args)
}

fn compress_paths_with(paths: &[PathBuf], app_dir: &Path, raw_args: &str) -> ExtractReport {
    let mut cfg = load_config(app_dir);
    cfg.add_args = raw_args.to_string();
    // reuse compress by temporarily writing? simpler to call compress after swapping env is messy.
    let Some(zip_dir) = resolve_zip_dir(&cfg, app_dir) else {
        return ExtractReport {
            ok: false,
            messages: vec!["7-Zip not found".into()],
        };
    };
    let seven = SevenZip::new(&zip_dir);
    let ext = crate::ini::archive_ext_from_args(raw_args);
    let extra = extra_add_args(raw_args);
    let parent = paths[0].parent().unwrap_or(Path::new("."));
    let name = if paths.len() == 1 {
        paths[0]
            .file_stem()
            .or_else(|| paths[0].file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "archive".into())
    } else {
        parent
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "archive".into())
    };
    let dest = unique_path(&parent.join(format!("{name}{ext}")));
    let out = seven.add(&dest, paths, &extra);
    if out.code != 0 {
        ExtractReport {
            ok: false,
            messages: vec![out.text],
        }
    } else {
        ExtractReport {
            ok: true,
            messages: vec![format!("created {}", dest.display())],
        }
    }
}

fn extra_add_args(raw: &str) -> Vec<String> {
    let ext = crate::ini::archive_ext_from_args(raw);
    let rest = raw
        .trim()
        .trim_start_matches(&ext)
        .trim()
        .trim_matches('"')
        .trim();
    let mut args: Vec<String> = rest.split_whitespace().map(|s| s.to_string()).collect();
    if ext.eq_ignore_ascii_case(".zip") && !args.iter().any(|a| a.starts_with("-t")) {
        args.insert(0, "-tzip".into());
    }
    args
}

pub fn summarize_batch(messages: &[String]) -> (usize, usize) {
    let mut ok = 0;
    let mut failed = 0;
    for msg in messages {
        if msg.contains(" -> ") {
            ok += 1;
        } else if !msg.contains("skipped duplicate volume") && !msg.starts_with(WARNING_PREFIX) {
            failed += 1;
        }
    }
    (ok, failed)
}

pub fn batch_warnings(messages: &[String]) -> Vec<&String> {
    messages.iter().filter(|m| m.starts_with(WARNING_PREFIX)).collect()
}

pub fn report_details(messages: &[String]) -> String {
    let clean = |s: &String| s.replace(r"\\?\", "");
    let mut parts = Vec::new();
    let fails = batch_failures(messages);
    if !fails.is_empty() {
        let lines: Vec<String> = fails.iter().map(|s| clean(s)).collect();
        parts.push(format!("以下文件未能解压：\n{}", lines.join("\n")));
    }
    let warns = batch_warnings(messages);
    if !warns.is_empty() {
        let lines: Vec<String> = warns
            .iter()
            .map(|s| clean(s).trim_start_matches(WARNING_PREFIX).to_string())
            .collect();
        parts.push(format!("以下文件有警告：\n{}", lines.join("\n")));
    }
    parts.join("\n\n")
}

pub fn batch_failures(messages: &[String]) -> Vec<&String> {
    messages
        .iter()
        .filter(|m| {
            !m.contains(" -> ") && !m.contains("skipped duplicate volume") && !m.starts_with(WARNING_PREFIX)
        })
        .collect()
}

#[cfg(test)]
mod batch_tests {
    use super::summarize_batch;

    #[test]
    fn counts_success_failure_and_skipped_volumes() {
        let messages = vec![
            "a.zip -> a".to_string(),
            "b.zip: password required or incorrect".to_string(),
            "c.7z.002 skipped duplicate volume".to_string(),
            "d.zip -> d.txt".to_string(),
        ];
        assert_eq!(summarize_batch(&messages), (2, 1));
    }
}
