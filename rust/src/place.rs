use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn unique_temp_dir(parent: &Path) -> io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = parent.join(format!("__7z{nanos}"));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn place_output(temp_dir: &Path, dest_dir: &Path, archive_stem: &str) -> io::Result<PathBuf> {
    let mut entries: Vec<PathBuf> = fs::read_dir(temp_dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    if entries.is_empty() {
        return Err(io::Error::new(io::ErrorKind::Other, "empty extract output"));
    }

    if entries.len() == 1 {
        let only = &entries[0];
        let name = only.file_name().unwrap();
        let dest = unique_path(&dest_dir.join(name));
        move_path(only, &dest)?;
        let _ = fs::remove_dir_all(temp_dir);
        return Ok(dest);
    }

    let dest = unique_path(&dest_dir.join(archive_stem));
    move_path(temp_dir, &dest)?;
    Ok(dest)
}

pub fn isolate_partial(temp_dir: &Path, dest_dir: &Path, archive_stem: &str) -> io::Result<PathBuf> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let dest = unique_path(&dest_dir.join(format!("{archive_stem}_解压不完整_{stamp}")));
    if temp_dir.exists() {
        move_path(temp_dir, &dest)?;
    }
    Ok(dest)
}

pub fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "out".into());
    let ext = path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    for i in 1..10_000 {
        let candidate = parent.join(format!("{stem}_{i}{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    parent.join(format!("{stem}_{}", std::process::id()))
}

fn move_path(src: &Path, dest: &Path) -> io::Result<()> {
    match fs::rename(src, dest) {
        Ok(()) => Ok(()),
        Err(_) => {
            if src.is_dir() {
                copy_dir(src, dest)?;
                fs::remove_dir_all(src)
            } else {
                fs::copy(src, dest)?;
                fs::remove_file(src)
            }
        }
    }
}

fn copy_dir(src: &Path, dest: &Path) -> io::Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let to = dest.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

pub fn dir_has_entries(path: &Path) -> bool {
    fs::read_dir(path)
        .map(|mut it| it.next().is_some())
        .unwrap_or(false)
}
