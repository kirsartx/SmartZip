use crate::volume::{detect_volume_group, VolumeGroup};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct SfxvPrepared {
    pub command_path: PathBuf,
    pub first_path: PathBuf,
    pub temp_dir: Option<PathBuf>,
    pub missing: Vec<String>,
}

impl Drop for SfxvPrepared {
    fn drop(&mut self) {
        if let Some(dir) = &self.temp_dir {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

pub fn prepare_sfxv(path: &Path) -> Result<Option<SfxvPrepared>, String> {
    let group = detect_volume_group(path);
    if !group.is_volume || group.kind != "sfxv" {
        return Ok(None);
    }
    if !group.missing.is_empty() || !group.first_path.is_file() {
        return Ok(Some(SfxvPrepared {
            command_path: path.to_path_buf(),
            first_path: group.first_path,
            temp_dir: None,
            missing: group.missing,
        }));
    }
    let offset = find_7z_offset(&group.first_path).ok_or_else(|| "SFXV 不是可识别的 7z 自解压".to_string())?;
    let members = sfxv_members(&group)?;
    let required: u64 = members
        .iter()
        .filter_map(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .sum();
    if let Ok(free) = crate::shell::available_bytes(path.parent().unwrap_or_else(|| Path::new("."))) {
        if !crate::shell::has_enough_space(free, required) {
            return Err("磁盘空间不足，无法合并分卷自解压".into());
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp_dir = path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("__smartzip_sfxv_{nanos}"));
    fs::create_dir_all(&temp_dir).map_err(|e| e.to_string())?;
    let dest = temp_dir.join("archive.7z");
    merge_pieces(&members, offset, &dest)?;
    Ok(Some(SfxvPrepared {
        command_path: dest,
        first_path: group.first_path,
        temp_dir: Some(temp_dir),
        missing: Vec::new(),
    }))
}

fn sfxv_members(group: &VolumeGroup) -> Result<Vec<PathBuf>, String> {
    let dir = group.first_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = group
        .first_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut members = vec![group.first_path.clone()];
    let mut idx = 1u32;
    loop {
        let candidate = dir.join(format!("{stem}.{idx:03}.sfxv"));
        if candidate.is_file() {
            members.push(candidate);
            idx += 1;
        } else {
            break;
        }
    }
    if members.len() < 2 {
        return Err("SFXV 分卷不完整".into());
    }
    Ok(members)
}

fn find_7z_offset(path: &Path) -> Option<u64> {
    let data = fs::read(path).ok()?;
    let limit = data.len().min(16 * 1024 * 1024);
    let sig = [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C];
    data[..limit]
        .windows(sig.len())
        .position(|w| w == sig)
        .map(|p| p as u64)
}

fn merge_pieces(members: &[PathBuf], first_offset: u64, dest: &Path) -> Result<(), String> {
    let mut out = File::create(dest).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 1024 * 1024];
    for (i, member) in members.iter().enumerate() {
        let mut input = File::open(member).map_err(|e| e.to_string())?;
        if i == 0 {
            input.seek(SeekFrom::Start(first_offset)).map_err(|e| e.to_string())?;
        }
        loop {
            let n = input.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
