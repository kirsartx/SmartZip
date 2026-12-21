use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn seven_zip() -> PathBuf {
    PathBuf::from(r"C:\Tool\7-Zip-Zstandard\7z.exe")
}

fn unique_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("smartzip-rs-rem-{label}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_ini(dir: &Path, extra: &str) {
    let body = format!(
        "[set]\nzipDir=C:\\Tool\\7-Zip-Zstandard\nnesting=1\nnestingMuilt=1\ndelSource=0\ntest=0\nhideRunSize=10\nopenOutputDir=0\n{extra}\n[password]\n1=\n[ext]\n1=zip\n2=rar\n3=7z\n4=001\n[extExp]\n1=^\\d+$\n[extForOpen]\n1=iso\n2=apk\n[7z]\nadd=.zip\nopenAdd=.zip\n[renameExt]\n1=mp+3<--->mp3\n[renameName]\n1=666666<--->\n[deleteExp]\n1=DELETEME\n[menu]\nunZipName=智能解压\nopenZipName=用7-Zip打开\naddZipName=压缩\nunZipCPName=手动指定代码页解压\n"
    );
    fs::write(dir.join("SmartZip.ini"), body).unwrap();
}

fn run_7z(args: &[&str]) {
    let status = Command::new(seven_zip()).args(args).status().expect("7z");
    assert!(status.success(), "7z {:?} -> {:?}", args, status.code());
}

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_SmartZip"))
}

fn context_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_Contextmenu"))
}

fn run_smartzip(app: &Path, args: &[&str]) -> std::process::Output {
    Command::new(bin())
        .args(args)
        .current_dir(app)
        .env("SMARTZIP_DIR", app)
        .env("SMARTZIP_NO_GUI", "1")
        .output()
        .expect("SmartZip")
}

#[test]
fn compress_single_file_creates_zip() {
    let root = unique_dir("a-file");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "");
    let src = work.join("note.txt");
    fs::write(&src, b"pack-me").unwrap();

    let out = run_smartzip(&app, &["a", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(work.join("note.zip").is_file());
}

#[test]
fn compress_each_folder_separately() {
    let root = unique_dir("a-dirs");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    let d1 = work.join("alpha");
    let d2 = work.join("beta");
    fs::create_dir_all(&d1).unwrap();
    fs::create_dir_all(&d2).unwrap();
    write_ini(&app, "");
    fs::write(d1.join("a.txt"), b"a").unwrap();
    fs::write(d2.join("b.txt"), b"b").unwrap();

    let out = run_smartzip(&app, &["a", d1.to_str().unwrap(), d2.to_str().unwrap()]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(work.join("alpha.zip").is_file());
    assert!(work.join("beta.zip").is_file());
}

#[test]
fn open_archive_reports_7zfm_target() {
    let root = unique_dir("open");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "");
    let src = work.join("doc.txt");
    fs::write(&src, b"open").unwrap();
    let zip = work.join("doc.zip");
    run_7z(&["a", "-tzip", zip.to_str().unwrap(), src.to_str().unwrap()]);

    let out = run_smartzip(&app, &["o", zip.to_str().unwrap()]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("7zFM.exe"), "{stdout}");
    assert!(stdout.to_ascii_lowercase().contains("doc.zip"), "{stdout}");
}

#[test]
fn selecting_second_split_volume_extracts_from_first() {
    let root = unique_dir("vol");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "");
    let payload = work.join("big.bin");
    fs::write(&payload, vec![7u8; 40_000]).unwrap();
    run_7z(&[
        "a",
        "-t7z",
        "-mx=0",
        "-v10k",
        work.join("pack.7z").to_str().unwrap(),
        payload.to_str().unwrap(),
    ]);
    fs::remove_file(&payload).unwrap();
    let second = work.join("pack.7z.002");
    assert!(second.is_file(), "expected split volume");

    let out = run_smartzip(&app, &["x", second.to_str().unwrap()]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(work.join("big.bin").is_file());
    assert!(work.join("pack.7z.001").is_file());
    assert!(work.join("pack.7z.002").is_file());
}

#[test]
fn missing_split_volume_fails_without_publishing() {
    let root = unique_dir("volmiss");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "");
    let payload = work.join("big.bin");
    fs::write(&payload, vec![9u8; 40_000]).unwrap();
    run_7z(&[
        "a",
        "-t7z",
        "-mx=0",
        "-v10k",
        work.join("pack.7z").to_str().unwrap(),
        payload.to_str().unwrap(),
    ]);
    fs::remove_file(&payload).unwrap();
    fs::remove_file(work.join("pack.7z.002")).unwrap();

    let out = run_smartzip(&app, &["x", work.join("pack.7z.001").to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(!work.join("big.bin").exists());
}

#[test]
fn postprocess_renames_and_deletes() {
    let root = unique_dir("post");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "");
    let src = work.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("song.mp+3"), b"id3").unwrap();
    fs::write(src.join("keep666666.txt"), b"k").unwrap();
    fs::write(src.join("DELETEME.txt"), b"x").unwrap();
    let zip = work.join("rules.zip");
    run_7z(&[
        "a",
        "-tzip",
        zip.to_str().unwrap(),
        src.join("*").to_str().unwrap(),
    ]);

    let out = run_smartzip(&app, &["x", zip.to_str().unwrap()]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let dest = work.join("rules");
    assert!(dest.join("song.mp3").is_file());
    assert!(dest.join("keep.txt").is_file());
    assert!(!dest.join("DELETEME.txt").exists());
}

#[test]
fn del_source_removes_clean_archive() {
    let root = unique_dir("del");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "delSource=1\n");
    let src = work.join("gone.txt");
    fs::write(&src, b"bye").unwrap();
    let zip = work.join("gone.zip");
    run_7z(&["a", "-tzip", zip.to_str().unwrap(), src.to_str().unwrap()]);
    fs::remove_file(&src).unwrap();

    let out = run_smartzip(&app, &["x", zip.to_str().unwrap()]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(work.join("gone.txt").is_file());
    assert!(!zip.exists());
}

#[test]
fn sfxv_split_extracts_without_touching_parts() {
    let root = unique_dir("sfxv");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "");
    let src = work.join("inside.txt");
    fs::write(&src, b"sfxv-body").unwrap();
    let seven = work.join("body.7z");
    run_7z(&["a", "-t7z", seven.to_str().unwrap(), src.to_str().unwrap()]);
    fs::remove_file(&src).unwrap();
    let mut blob = b"MZ-fake-stub-not-a-real-exe".to_vec();
    blob.extend_from_slice(&fs::read(&seven).unwrap());
    fs::remove_file(&seven).unwrap();
    let mid = blob.len() / 2;
    fs::write(work.join("pack.exe"), &blob[..mid]).unwrap();
    fs::write(work.join("pack.001.sfxv"), &blob[mid..]).unwrap();

    let out = run_smartzip(&app, &["x", work.join("pack.001.sfxv").to_str().unwrap()]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(fs::read(work.join("inside.txt")).unwrap(), b"sfxv-body");
    assert!(work.join("pack.exe").is_file());
    assert!(work.join("pack.001.sfxv").is_file());
}

#[test]
fn no_args_opens_settings_in_headless_mode() {
    let root = unique_dir("set");
    let app = root.join("app");
    fs::create_dir_all(&app).unwrap();
    write_ini(&app, "");
    let out = run_smartzip(&app, &[]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("SmartZip.ini"), "{stdout}");
}

#[test]
fn contextmenu_forwards_selected_file() {
    let root = unique_dir("ctx");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "");
    fs::copy(bin(), app.join("SmartZip.exe")).unwrap();
    let src = work.join("one.txt");
    fs::write(&src, b"ctx").unwrap();
    let zip = work.join("one.zip");
    run_7z(&["a", "-tzip", zip.to_str().unwrap(), src.to_str().unwrap()]);
    fs::remove_file(&src).unwrap();

    let out = Command::new(context_bin())
        .args(["x", zip.to_str().unwrap()])
        .current_dir(&app)
        .env("SMARTZIP_DIR", &app)
        .env("SMARTZIP_NO_GUI", "1")
        .env("SMARTZIP_NO_CLIPBOARD_COPY", "1")
        .output()
        .expect("Contextmenu");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(fs::read(work.join("one.txt")).unwrap(), b"ctx");
}

#[test]
fn codepage_extract_accepts_xc() {
    let root = unique_dir("xc");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "");
    let src = work.join("cp.txt");
    fs::write(&src, b"cp").unwrap();
    let zip = work.join("cp.zip");
    run_7z(&["a", "-tzip", zip.to_str().unwrap(), src.to_str().unwrap()]);
    fs::remove_file(&src).unwrap();

    let out = Command::new(bin())
        .args(["xc", zip.to_str().unwrap()])
        .current_dir(&app)
        .env("SMARTZIP_DIR", &app)
        .env("SMARTZIP_NO_GUI", "1")
        .env("SMARTZIP_CODEPAGE", "65001")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(fs::read(work.join("cp.txt")).unwrap(), b"cp");
}

#[test]
fn progress_callback_reports_each_archive_in_order() {
    let root = unique_dir("progress");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "");
    let mut zips = Vec::new();
    for name in ["one", "two"] {
        let src = work.join(format!("{name}.txt"));
        fs::write(&src, name.as_bytes()).unwrap();
        let zip = work.join(format!("{name}.zip"));
        run_7z(&["a", "-tzip", zip.to_str().unwrap(), src.to_str().unwrap()]);
        fs::remove_file(&src).unwrap();
        zips.push(zip);
    }
    let mut seen = Vec::new();
    let report = smartzip::extract::extract_paths_with_progress(
        &zips,
        &smartzip::ExtractOptions { app_dir: app.clone(), ..Default::default() },
        |index, total, path| seen.push((index, total, path.file_name().unwrap().to_string_lossy().into_owned())),
    );
    assert!(report.ok, "{:?}", report.messages);
    assert_eq!(
        seen,
        vec![(1, 2, "one.zip".to_string()), (2, 2, "two.zip".to_string())]
    );
}

#[test]
fn zip_dir_check_reports_missing_7z() {
    let root = unique_dir("zipdir");
    assert!(!smartzip::ini::zip_dir_has_7z(root.to_str().unwrap(), &root));
    assert!(smartzip::ini::zip_dir_has_7z(r"C:\Tool\7-Zip-Zstandard", &root));
}

#[test]
fn contextmenu_multi_select_is_forwarded_as_one_batch() {
    let root = unique_dir("ctxbatch");
    let app = root.join("app");
    let work = root.join("work");
    let spool = root.join("spool");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "");
    fs::copy(bin(), app.join("SmartZip.exe")).unwrap();
    let mut zips = Vec::new();
    for name in ["a", "b", "c"] {
        let src = work.join(format!("{name}.txt"));
        fs::write(&src, name.as_bytes()).unwrap();
        let zip = work.join(format!("{name}.zip"));
        run_7z(&["a", "-tzip", zip.to_str().unwrap(), src.to_str().unwrap()]);
        fs::remove_file(&src).unwrap();
        zips.push(zip);
    }
    let children: Vec<_> = zips
        .iter()
        .map(|zip| {
            Command::new(context_bin())
                .args(["x", zip.to_str().unwrap()])
                .env("SMARTZIP_DIR", &app)
                .env("SMARTZIP_NO_GUI", "1")
                .env("SMARTZIP_CTX_SPOOL", &spool)
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let outputs: Vec<String> = children
        .into_iter()
        .map(|c| String::from_utf8_lossy(&c.wait_with_output().unwrap().stdout).into_owned())
        .collect();
    let leaders: Vec<&String> = outputs.iter().filter(|o| o.contains("forwarded")).collect();
    assert_eq!(leaders.len(), 1, "{outputs:?}");
    assert!(leaders[0].contains("forwarded 3"), "{outputs:?}");
    for name in ["a", "b", "c"] {
        assert_eq!(fs::read(work.join(format!("{name}.txt"))).unwrap(), name.as_bytes());
    }
}

#[test]
fn archive_with_warning_is_published_but_source_kept() {
    let root = unique_dir("warn");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "delSource=1\n");
    let src = work.join("w.txt");
    fs::write(&src, b"warn").unwrap();
    let archive = work.join("w.7z");
    run_7z(&["a", "-t7z", archive.to_str().unwrap(), src.to_str().unwrap()]);
    fs::remove_file(&src).unwrap();
    let mut f = fs::OpenOptions::new().append(true).open(&archive).unwrap();
    std::io::Write::write_all(&mut f, b"JUNKJUNKJUNK").unwrap();
    drop(f);

    let report = smartzip::extract_paths(
        &[archive.clone()],
        &smartzip::ExtractOptions { app_dir: app.clone(), ..Default::default() },
    );
    assert!(report.ok, "{:?}", report.messages);
    assert_eq!(fs::read(work.join("w.txt")).unwrap(), b"warn");
    assert!(archive.exists(), "source must be kept when 7-Zip warns");
    let (ok, failed) = smartzip::extract::summarize_batch(&report.messages);
    assert_eq!((ok, failed), (1, 0), "{:?}", report.messages);
    assert_eq!(smartzip::extract::batch_warnings(&report.messages).len(), 1, "{:?}", report.messages);
}

#[test]
fn cancelled_extraction_leaves_no_output() {
    let root = unique_dir("cancel");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "");
    let src = work.join("big.bin");
    let mut data = vec![0u8; 32 * 1024 * 1024];
    let mut x: u32 = 1;
    for b in data.iter_mut() {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *b = x as u8;
    }
    fs::write(&src, &data).unwrap();
    let archive = work.join("big.7z");
    run_7z(&["a", "-t7z", "-mx=1", archive.to_str().unwrap(), src.to_str().unwrap()]);
    fs::remove_file(&src).unwrap();

    let progress = smartzip::extract::Progress::default();
    progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let report = smartzip::extract_paths(
        &[archive.clone()],
        &smartzip::ExtractOptions { app_dir: app.clone(), progress: Some(progress), ..Default::default() },
    );
    assert!(!report.ok);
    assert!(report.messages[0].contains("已取消"), "{:?}", report.messages);
    let leftovers: Vec<_> = fs::read_dir(&work)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n != "big.7z")
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn progress_reaches_completion_for_streamed_extraction() {
    let root = unique_dir("pct");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, "");
    let src = work.join("p.txt");
    fs::write(&src, vec![b'p'; 200_000]).unwrap();
    let archive = work.join("p.7z");
    run_7z(&["a", "-t7z", archive.to_str().unwrap(), src.to_str().unwrap()]);
    fs::remove_file(&src).unwrap();

    let progress = smartzip::extract::Progress::default();
    let report = smartzip::extract_paths(
        &[archive],
        &smartzip::ExtractOptions { app_dir: app, progress: Some(progress.clone()), ..Default::default() },
    );
    assert!(report.ok, "{:?}", report.messages);
    assert_eq!(progress.percent.load(std::sync::atomic::Ordering::Relaxed), 100);
    assert!(progress.label.lock().unwrap().contains("p.7z"));
    assert_eq!(fs::read(work.join("p.txt")).unwrap().len(), 200_000);
}
