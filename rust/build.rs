use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=res/app.rc");
    println!("cargo:rerun-if-changed=res/app.manifest");
    println!("cargo:rerun-if-changed=res/ico.ico");
    let target = env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") || !target.contains("gnu") {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("app_res.o");
    let res_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("res");
    // windres shells out to "gcc" for preprocessing; name it explicitly so a PATH
    // rewritten by rustup cannot hide it.
    let windres = find_on_path("windres.exe").unwrap_or_else(|| PathBuf::from("windres"));
    let mut cmd = Command::new(&windres);
    cmd.current_dir(&res_dir);
    if let Some(gcc) = windres.parent().map(|d| d.join("gcc.exe")).filter(|p| p.is_file()) {
        cmd.arg(format!("--preprocessor={}", gcc.display()))
            .args(["--preprocessor-arg=-E", "--preprocessor-arg=-xc-header", "--preprocessor-arg=-DRC_INVOKED"]);
    }
    let result = cmd.args(["-i", "app.rc", "-O", "coff", "-o"]).arg(&out).output();
    match result {
        Ok(o) if o.status.success() => println!("cargo:rustc-link-arg-bins={}", out.display()),
        Ok(o) => println!(
            "cargo:warning=windres failed: {}",
            String::from_utf8_lossy(&o.stderr).replace('\n', " ")
        ),
        Err(e) => println!("cargo:warning=windres not runnable: {e}"),
    }
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}
