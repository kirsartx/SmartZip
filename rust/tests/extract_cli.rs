use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn seven_zip() -> PathBuf {
    let p = PathBuf::from(r"C:\Tool\7-Zip-Zstandard\7z.exe");
    assert!(p.is_file(), "7-Zip Zstandard is required at {}", p.display());
    p
}

fn unique_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("smartzip-rs-{label}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_ini(dir: &Path, passwords: &[&str]) {
    let mut body = String::from(
        "[set]\nzipDir=C:\\Tool\\7-Zip-Zstandard\nnesting=1\nnestingMuilt=1\ndelSource=0\ntest=0\nhideRunSize=10\n\n[password]\n",
    );
    if passwords.is_empty() {
        body.push_str("1=\n");
    } else {
        for (i, p) in passwords.iter().enumerate() {
            body.push_str(&format!("{}={}\n", i + 1, p));
        }
    }
    body.push_str("\n[ext]\n1=zip\n2=rar\n3=7z\n4=001\n\n[extExp]\n1=^\\d+$\n");
    fs::write(dir.join("SmartZip.ini"), body).unwrap();
}

fn run_7z(args: &[&str]) {
    let status = Command::new(seven_zip())
        .args(args)
        .status()
        .expect("spawn 7z");
    assert!(status.success(), "7z {:?} failed: {:?}", args, status.code());
}

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_SmartZip"))
}

fn run_smartzip(app: &Path, args: &[&str]) -> std::process::Output {
    Command::new(bin())
        .args(args)
        .current_dir(app)
        .env("SMARTZIP_DIR", app)
        .env("SMARTZIP_NO_GUI", "1")
        .output()
        .expect("spawn SmartZip")
}

#[test]
fn extracts_multi_file_zip_into_named_folder() {
    let root = unique_dir("multi");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, &[]);

    let src = work.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("a.txt"), b"alpha").unwrap();
    fs::write(src.join("b.txt"), b"beta").unwrap();
    let zip = work.join("pack.zip");
    run_7z(&[
        "a",
        "-tzip",
        zip.to_str().unwrap(),
        src.join("*").to_str().unwrap(),
    ]);

    let out = run_smartzip(&app, &["x", zip.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(fs::read(work.join("pack").join("a.txt")).unwrap(), b"alpha");
    assert_eq!(fs::read(work.join("pack").join("b.txt")).unwrap(), b"beta");
}

#[test]
fn extracts_single_file_zip_into_current_folder() {
    let root = unique_dir("single");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, &[]);

    let src = work.join("only.txt");
    fs::write(&src, b"solo").unwrap();
    let zip = work.join("one.zip");
    run_7z(&["a", "-tzip", zip.to_str().unwrap(), src.to_str().unwrap()]);

    let out = run_smartzip(&app, &["x", zip.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(fs::read(work.join("only.txt")).unwrap(), b"solo");
    assert!(!work.join("one").exists());
}

#[test]
fn tries_ini_password_for_encrypted_zip() {
    let root = unique_dir("pass");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, &["wrong", "secret"]);

    let src = work.join("hidden.txt");
    fs::write(&src, b"classified").unwrap();
    let zip = work.join("locked.zip");
    run_7z(&[
        "a",
        "-tzip",
        "-psecret",
        "-mem=AES256",
        zip.to_str().unwrap(),
        src.to_str().unwrap(),
    ]);

    let out = run_smartzip(&app, &["x", zip.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(fs::read(work.join("hidden.txt")).unwrap(), b"classified");
}

#[test]
fn extracts_nested_zip_when_nesting_enabled() {
    let root = unique_dir("nest");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, &[]);

    let inner_src = work.join("inner.txt");
    fs::write(&inner_src, b"deep").unwrap();
    let inner_zip = work.join("inner.zip");
    run_7z(&[
        "a",
        "-tzip",
        inner_zip.to_str().unwrap(),
        inner_src.to_str().unwrap(),
    ]);
    let outer = work.join("outer.zip");
    run_7z(&[
        "a",
        "-tzip",
        outer.to_str().unwrap(),
        inner_zip.to_str().unwrap(),
    ]);

    let out = run_smartzip(&app, &["x", outer.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(fs::read(work.join("inner.txt")).unwrap(), b"deep");
}

#[test]
fn extracts_zip_disguised_as_jpg() {
    let root = unique_dir("photo");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, &[]);

    let src = work.join("pic.txt");
    fs::write(&src, b"photo-pack").unwrap();
    let zip = work.join("real.zip");
    run_7z(&["a", "-tzip", zip.to_str().unwrap(), src.to_str().unwrap()]);
    let disguised = work.join("cover.jpg");
    fs::rename(&zip, &disguised).unwrap();

    let out = run_smartzip(&app, &["x", disguised.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(fs::read(work.join("pic.txt")).unwrap(), b"photo-pack");
}

#[test]
fn failed_password_does_not_publish_output() {
    let root = unique_dir("badpass");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, &["nope"]);

    let src = work.join("hidden.txt");
    fs::write(&src, b"classified").unwrap();
    let zip = work.join("locked.zip");
    run_7z(&[
        "a",
        "-tzip",
        "-psecret",
        "-mem=AES256",
        zip.to_str().unwrap(),
        src.to_str().unwrap(),
    ]);
    fs::remove_file(&src).unwrap();

    let out = run_smartzip(&app, &["x", zip.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(!work.join("hidden.txt").exists());
    let published: Vec<_> = fs::read_dir(&work)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n != "locked.zip" && n != "hidden.txt")
        .collect();
    assert!(
        published.iter().all(|n| n.contains("解压不完整") || n.starts_with("__7z")),
        "unexpected published names: {published:?}"
    );
}

#[test]
fn wrong_password_error_is_chinese_and_names_the_file() {
    let root = unique_dir("cnerr");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, &["nope"]);
    let src = work.join("secret.txt");
    fs::write(&src, b"x").unwrap();
    let zip = work.join("locked.zip");
    run_7z(&["a", "-tzip", "-psecret", "-mem=AES256", zip.to_str().unwrap(), src.to_str().unwrap()]);
    fs::remove_file(&src).unwrap();

    let out = run_smartzip(&app, &["x", zip.to_str().unwrap()]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(err.contains("locked.zip：密码错误"), "{err}");
    assert!(!err.contains(r"\\?\"), "{err}");
}

#[test]
fn successful_password_is_counted_and_kept_as_last_pass() {
    let root = unique_dir("count");
    let app = root.join("app");
    let work = root.join("work");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&work).unwrap();
    write_ini(&app, &["other", "secret"]);
    let src = work.join("c.txt");
    fs::write(&src, b"c").unwrap();
    let zip = work.join("c.zip");
    run_7z(&["a", "-tzip", "-psecret", zip.to_str().unwrap(), src.to_str().unwrap()]);
    fs::remove_file(&src).unwrap();

    let out = run_smartzip(&app, &["x", zip.to_str().unwrap()]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let cfg = smartzip::ini::load_config(&app);
    assert_eq!(cfg.last_pass, "secret");
    assert_eq!(cfg.password_sort, vec![0, 1]);
    let bytes = fs::read(app.join("SmartZip.ini")).unwrap();
    assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
}
