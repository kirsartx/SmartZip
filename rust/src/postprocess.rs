use crate::ini::Config;
use crate::shell::recycle_or_delete;
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

pub fn apply_rules(root: &Path, cfg: &Config) {
    let mut paths = Vec::new();
    collect(root, &mut paths);
    paths.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for path in paths {
        apply_one(&path, cfg);
    }
    if root.is_dir() {
        apply_one(root, cfg);
    }
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect(&p, out);
        }
        out.push(p);
    }
}

fn apply_one(path: &Path, cfg: &Config) {
    if !path.exists() {
        return;
    }
    if path.is_dir() {
        let empty = fs::read_dir(path).map(|mut it| it.next().is_none()).unwrap_or(false);
        if empty {
            let _ = recycle_or_delete(path, true);
            return;
        }
    }
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if cfg.delete_ext.iter().any(|e| e.eq_ignore_ascii_case(&ext))
        || cfg.delete_name.iter().any(|n| name.contains(n))
        || cfg
            .delete_exp
            .iter()
            .any(|pat| Regex::new(pat).map(|re| re.is_match(&name)).unwrap_or(false))
    {
        let _ = recycle_or_delete(path, true);
        return;
    }
    if path.is_dir() {
        return;
    }
    let mut new_name = name.clone();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    for rule in &cfg.rename_ext {
        if ext == rule.left {
            new_name = format!("{stem}.{}", rule.right);
            break;
        }
    }
    for rule in &cfg.rename_name {
        if new_name.contains(&rule.left) {
            new_name = new_name.replace(&rule.left, &rule.right);
        }
    }
    for rule in &cfg.rename_exp {
        if let Ok(re) = Regex::new(&rule.left) {
            if re.is_match(&new_name) {
                new_name = re.replace_all(&new_name, rule.right.as_str()).into_owned();
            }
        }
    }
    if new_name != name {
        let dest = path.with_file_name(new_name);
        let _ = fs::rename(path, dest);
    }
}
