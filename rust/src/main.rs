#![windows_subsystem = "windows"]

use smartzip::{compress_paths_with_progress, extract_paths, open_paths, show_settings, ExtractOptions};
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args: Vec<String> = env::args().skip(1).collect();
    let app_dir = env::var_os("SMARTZIP_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        })
        .unwrap_or_else(|| PathBuf::from("."));

    if args.is_empty() {
        return ExitCode::from(show_settings(&app_dir) as u8);
    }

    let gui = env::var("SMARTZIP_NO_GUI").ok().as_deref() != Some("1");
    let mut action = "x".to_string();
    let mut codepage = env::var("SMARTZIP_CODEPAGE").ok();
    if matches!(args[0].as_str(), "x" | "xc" | "o" | "a") {
        action = args.remove(0);
        if action == "xc" && codepage.is_none() {
            if gui {
                let cfg = smartzip::ini::load_config(&app_dir);
                match smartzip::dialogs::ask_codepage(&cfg.codepages) {
                    Some(cp) => {
                        let builtin = smartzip::dialogs::BUILTIN_CODEPAGES.iter().any(|(_, c)| *c == cp);
                        if !builtin && !cfg.codepages.contains(&cp) {
                            let mut custom = cfg.codepages.clone();
                            custom.push(cp.clone());
                            let _ = smartzip::ini::save_codepages(&app_dir, &custom);
                        }
                        codepage = Some(cp);
                    }
                    None => return ExitCode::from(2),
                }
            } else {
                codepage = Some("936".into());
            }
        }
    }

    let paths: Vec<PathBuf> = args
        .into_iter()
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect();
    if paths.is_empty() {
        return ExitCode::from(2);
    }

    let is_extract = !matches!(action.as_str(), "a" | "o");
    let app_dir_for_retry = app_dir.clone();
    let report = match action.as_str() {
        "a" => {
            let total = path_bytes(&paths);
            let threshold = smartzip::ini::load_config(&app_dir).hide_run_size as u64 * 1024 * 1024;
            let show_window = gui && total >= threshold;
            let progress = smartzip::extract::Progress::default();
            if show_window {
                let app_dir = app_dir.clone();
                let paths = paths.clone();
                let progress_for_work = progress.clone();
                smartzip::dialogs::run_with_progress(progress, move || {
                    compress_paths_with_progress(&paths, &app_dir, Some(progress_for_work))
                })
            } else {
                compress_paths_with_progress(&paths, &app_dir, None)
            }
        }
        "o" => open_paths(&paths, &app_dir),
        _ => {
            let total = path_bytes(&paths);
            let threshold = smartzip::ini::load_config(&app_dir).hide_run_size as u64 * 1024 * 1024;
            let show_window = gui && total >= threshold;
            let progress = smartzip::extract::Progress::default();
            let options = ExtractOptions {
                app_dir,
                codepage,
                clipboard: if gui { smartzip::shell::clipboard_text() } else { None },
                ask_password: if gui { Some(smartzip::dialogs::ask_password) } else { None },
                progress: show_window.then(|| progress.clone()),
            };
            if show_window {
                let paths_for_work = paths.clone();
                smartzip::dialogs::run_with_progress(progress, move || extract_paths(&paths_for_work, &options))
            } else {
                extract_paths(&paths, &options)
            }
        }
    };
    for msg in &report.messages {
        if report.ok {
            println!("{msg}");
        } else {
            eprintln!("{msg}");
        }
    }
    if gui {
        let failures = smartzip::extract::batch_failures(&report.messages);
        let all_cancelled = !failures.is_empty() && failures.iter().all(|m| m.ends_with("：已取消"));
        let details = smartzip::extract::report_details(&report.messages);
        if all_cancelled {
            smartzip::dialogs::toast("已取消解压");
        } else if is_extract && (!details.is_empty() || paths.len() > 1) {
            show_extract_results(&paths, &app_dir_for_retry, &report);
        } else if report.ok && is_extract {
            let (ok, _) = smartzip::extract::summarize_batch(&report.messages);
            smartzip::dialogs::toast(&format!("处理完成：{ok} 个"));
        } else if report.ok && action == "a" {
            smartzip::dialogs::toast("压缩完成");
        } else if !report.ok && report.messages.iter().any(|m| m.contains("已取消")) {
            smartzip::dialogs::toast("已取消压缩");
        } else if !report.ok && !report.messages.is_empty() {
            smartzip::shell::message(&report.messages.join("\n"));
        }
    }
    if report.ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn show_extract_results(paths: &[PathBuf], app_dir: &PathBuf, report: &smartzip::ExtractReport) {
    let rows = smartzip::extract::result_rows(&report.messages);
    loop {
        match smartzip::dialogs::show_results(&rows) {
            smartzip::dialogs::ResultAction::Open(path) => smartzip::shell::open_path(&path),
            smartzip::dialogs::ResultAction::Retry => {
                let options = ExtractOptions {
                    app_dir: app_dir.clone(),
                    ask_password: Some(smartzip::dialogs::ask_password),
                    clipboard: smartzip::shell::clipboard_text(),
                    ..Default::default()
                };
                let again = extract_paths(paths, &options);
                let rows = smartzip::extract::result_rows(&again.messages);
                if again.ok && smartzip::extract::batch_warnings(&again.messages).is_empty() {
                    smartzip::dialogs::toast("重试完成");
                    break;
                }
                let _ = smartzip::dialogs::show_results(&rows);
                break;
            }
            smartzip::dialogs::ResultAction::Password => {
                if let Some(path) = paths.first() {
                    if let Some(answer) = smartzip::dialogs::ask_password(path, true) {
                        let options = ExtractOptions {
                            app_dir: app_dir.clone(),
                            ask_password: Some(smartzip::dialogs::ask_password),
                            clipboard: Some(answer.password),
                            ..Default::default()
                        };
                        let again = extract_paths(paths, &options);
                        let _ = smartzip::dialogs::show_results(&smartzip::extract::result_rows(&again.messages));
                    }
                }
                break;
            }
            smartzip::dialogs::ResultAction::Close => break,
        }
    }
}

fn path_bytes(paths: &[PathBuf]) -> u64 {
    paths.iter().map(|path| path_size(path)).sum()
}

fn path_size(path: &std::path::Path) -> u64 {
    if path.is_file() {
        return std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            total += path_size(&entry.path());
        }
    }
    total
}
