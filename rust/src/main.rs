#![windows_subsystem = "windows"]

use smartzip::{compress_paths, extract_paths, open_paths, show_settings, ExtractOptions};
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
    let report = match action.as_str() {
        "a" => compress_paths(&paths, &app_dir),
        "o" => open_paths(&paths, &app_dir),
        _ => {
            let total: u64 = paths
                .iter()
                .filter_map(|p| std::fs::metadata(p).ok())
                .map(|m| m.len())
                .sum();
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
                smartzip::dialogs::run_with_progress(progress, move || extract_paths(&paths, &options))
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
        } else if !details.is_empty() {
            smartzip::shell::message(&details);
        } else if report.ok && is_extract {
            let (ok, _) = smartzip::extract::summarize_batch(&report.messages);
            smartzip::dialogs::toast(&format!("处理完成：{ok} 个"));
        } else if report.ok && action == "a" {
            smartzip::dialogs::toast("压缩完成");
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
