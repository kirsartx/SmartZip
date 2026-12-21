use regex::Regex;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct VolumeGroup {
    pub is_volume: bool,
    pub first_path: PathBuf,
    pub missing: Vec<String>,
    pub kind: String,
}

pub fn detect_volume_group(path: &Path) -> VolumeGroup {
    let empty = VolumeGroup {
        is_volume: false,
        first_path: path.to_path_buf(),
        missing: Vec::new(),
        kind: String::new(),
    };
    let Some(name) = path.file_name().map(|s| s.to_string_lossy().into_owned()) else {
        return empty;
    };
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let siblings = sibling_names(dir);
    detect_named(&name, dir, &siblings).unwrap_or(empty)
}

fn sibling_names(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .map(|it| {
            it.filter_map(|e| e.ok())
                .filter(|e| e.path().is_file())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn detect_named(sel: &str, dir: &Path, names: &[String]) -> Option<VolumeGroup> {
    let lower = sel.to_ascii_lowercase();
    let name_map: BTreeMap<String, String> = names
        .iter()
        .map(|n| (n.to_ascii_lowercase(), n.clone()))
        .collect();

    if let Some(caps) = Regex::new(r"(?i)^(.+)\.(exe|\d{3}\.sfxv)$").ok()?.captures(sel) {
        let base = caps.get(1)?.as_str();
        let selected = caps.get(2)?.as_str();
        let selected_idx = if selected.eq_ignore_ascii_case("exe") {
            0
        } else {
            selected[..3].parse::<u32>().ok()?
        };
        let mut pieces = BTreeMap::new();
        let mut max_piece = selected_idx;
        let re = Regex::new(&format!(r"(?i)^{}\.([0-9]{{3}})\.sfxv$", regex::escape(base))).ok()?;
        for n in names {
            if let Some(c) = re.captures(n) {
                let idx: u32 = c.get(1)?.as_str().parse().ok()?;
                if idx > 0 {
                    pieces.insert(idx, n.clone());
                    max_piece = max_piece.max(idx);
                }
            }
        }
        if selected_idx == 0 && pieces.is_empty() {
            return None;
        }
        let first_name = name_map
            .get(&format!("{}.exe", base.to_ascii_lowercase()))
            .cloned()
            .unwrap_or_else(|| format!("{base}.exe"));
        let mut missing = Vec::new();
        if !name_map.contains_key(&format!("{}.exe", base.to_ascii_lowercase())) {
            missing.push(format!("{base}.exe"));
        }
        for i in 1..=max_piece {
            if !pieces.contains_key(&i) {
                missing.push(format!("{base}.{i:03}.sfxv"));
            }
        }
        return Some(VolumeGroup {
            is_volume: true,
            first_path: dir.join(first_name),
            missing,
            kind: "sfxv".into(),
        });
    }

    if let Some(caps) = Regex::new(r"(?i)^(.+)\.part(\d+)\.rar$").ok()?.captures(sel) {
        let base = caps.get(1)?.as_str();
        let digits = caps.get(2)?.as_str();
        let width = digits.len();
        let sel_idx: u32 = digits.parse().ok()?;
        return Some(numeric_group(
            dir,
            names,
            &name_map,
            &format!("{base}.part"),
            ".rar",
            width,
            sel_idx,
            1,
        ));
    }

    if let Some(caps) = Regex::new(r"(?i)^(.+)\.r(\d{2})$").ok()?.captures(sel) {
        if !lower.ends_with(".rar") {
            let base = caps.get(1)?.as_str();
            return Some(old_rar_group(dir, names, &name_map, base, sel));
        }
    }

    if let Some(caps) = Regex::new(r"(?i)^(.+)\.rar$").ok()?.captures(sel) {
        if !lower.contains(".part") {
            let base = caps.get(1)?.as_str();
            let re = Regex::new(&format!(r"(?i)^{}\.r\d{{2}}$", regex::escape(base))).ok()?;
            if names.iter().any(|n| re.is_match(n)) {
                return Some(old_rar_group(dir, names, &name_map, base, sel));
            }
        }
    }

    if let Some(caps) = Regex::new(r"(?i)^(.+)\.(\d+)$").ok()?.captures(sel) {
        let stem = caps.get(1)?.as_str();
        let digits = caps.get(2)?.as_str();
        let width = digits.len();
        let sel_idx: u32 = digits.parse().ok()?;
        if sel_idx < 1 {
            return None;
        }
        let re = Regex::new(&format!(r"(?i)^{}\.(\d+)$", regex::escape(stem))).ok()?;
        let mut indices = HashSet::new();
        for n in names {
            if let Some(c) = re.captures(n) {
                if c.get(1)?.as_str().len() == width {
                    if let Ok(idx) = c.get(1)?.as_str().parse::<u32>() {
                        if idx >= 1 {
                            indices.insert(idx);
                        }
                    }
                }
            }
        }
        indices.insert(sel_idx);
        if !pattern_d_evidence(stem, sel_idx, &indices) {
            return None;
        }
        return Some(numeric_group(
            dir, names, &name_map, stem, "", width, sel_idx, 1,
        ));
    }

    None
}

fn pattern_d_evidence(stem: &str, sel_idx: u32, indices: &HashSet<u32>) -> bool {
    let lower = stem.to_ascii_lowercase();
    if lower.ends_with(".7z")
        || lower.ends_with(".zip")
        || lower.ends_with(".rar")
        || lower.ends_with(".tar")
        || lower.ends_with(".wim")
    {
        return true;
    }
    if sel_idx == 1 {
        return true;
    }
    indices.iter().any(|idx| *idx >= 1 && *idx != sel_idx)
}

fn numeric_group(
    dir: &Path,
    names: &[String],
    name_map: &BTreeMap<String, String>,
    stem: &str,
    suffix: &str,
    width: usize,
    sel_idx: u32,
    first_idx: u32,
) -> VolumeGroup {
    let re = if suffix.is_empty() {
        Regex::new(&format!(r"(?i)^{}\.(\d+)$", regex::escape(stem))).unwrap()
    } else {
        Regex::new(&format!(
            r"(?i)^{}(\d+){}$",
            regex::escape(stem),
            regex::escape(suffix)
        ))
        .unwrap()
    };
    let mut max_idx = sel_idx;
    let mut present = BTreeMap::new();
    for n in names {
        if let Some(c) = re.captures(n) {
            let digits = c.get(1).unwrap().as_str();
            if digits.len() == width {
                if let Ok(idx) = digits.parse::<u32>() {
                    present.insert(idx, n.clone());
                    max_idx = max_idx.max(idx);
                }
            }
        }
    }
    let first_name = present
        .get(&first_idx)
        .cloned()
        .unwrap_or_else(|| format!("{stem}{first_idx:0width$}{suffix}"));
    let mut missing = Vec::new();
    for idx in first_idx..=max_idx {
        if !present.contains_key(&idx) {
            missing.push(format!("{stem}{idx:0width$}{suffix}"));
        }
    }
    let _ = name_map;
    VolumeGroup {
        is_volume: true,
        first_path: dir.join(first_name),
        missing,
        kind: "numeric".into(),
    }
}

fn old_rar_group(
    dir: &Path,
    names: &[String],
    name_map: &BTreeMap<String, String>,
    base: &str,
    _sel: &str,
) -> VolumeGroup {
    let first = name_map
        .get(&format!("{}.rar", base.to_ascii_lowercase()))
        .cloned()
        .unwrap_or_else(|| format!("{base}.rar"));
    let re = Regex::new(&format!(r"(?i)^{}\.r(\d{{2}})$", regex::escape(base))).unwrap();
    let mut max_r: i32 = -1;
    let mut present = HashSet::new();
    for n in names {
        if let Some(c) = re.captures(n) {
            if let Ok(v) = c.get(1).unwrap().as_str().parse::<i32>() {
                present.insert(v);
                max_r = max_r.max(v);
            }
        }
    }
    let mut missing = Vec::new();
    if !name_map.contains_key(&format!("{}.rar", base.to_ascii_lowercase())) {
        missing.push(format!("{base}.rar"));
    }
    for r in 0..=max_r {
        if !present.contains(&(r as i32)) {
            missing.push(format!("{base}.r{r:02}"));
        }
    }
    VolumeGroup {
        is_volume: true,
        first_path: dir.join(first),
        missing,
        kind: "rar".into(),
    }
}
