use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct PairRule {
    pub left: String,
    pub right: String,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub zip_dir: String,
    pub target_dir: String,
    pub nesting: bool,
    pub nesting_multi: bool,
    pub del_source: bool,
    pub del_when_has_pass: bool,
    pub auto_add_pass: bool,
    pub add_dir_to_pass: bool,
    pub open_output_dir: bool,
    pub last_pass: String,
    pub passwords: Vec<String>,
    pub password_sort: Vec<u32>,
    pub codepages: Vec<String>,
    pub extensions: Vec<String>,
    pub extension_regex: Vec<String>,
    pub ext_for_open: Vec<String>,
    pub exclude_ext: Vec<String>,
    pub exclude_name: Vec<String>,
    pub rename_ext: Vec<PairRule>,
    pub rename_name: Vec<PairRule>,
    pub rename_exp: Vec<PairRule>,
    pub delete_ext: Vec<String>,
    pub delete_name: Vec<String>,
    pub delete_exp: Vec<String>,
    pub add_args: String,
    pub open_add_args: String,
    pub unzip_name: String,
    pub open_name: String,
    pub add_name: String,
    pub unzip_cp_name: String,
    pub icon: String,
    pub test: bool,
    pub cmd_log: bool,
    pub log_level: u32,
    pub hide_run_size: u32,
    pub auto_remove_pass: u32,
    pub dynamic_pass_sort: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            zip_dir: String::new(),
            target_dir: String::new(),
            nesting: true,
            nesting_multi: false,
            del_source: false,
            del_when_has_pass: false,
            auto_add_pass: false,
            add_dir_to_pass: false,
            open_output_dir: false,
            last_pass: String::new(),
            passwords: Vec::new(),
            password_sort: Vec::new(),
            codepages: Vec::new(),
            extensions: vec![
                "zip".into(),
                "rar".into(),
                "7z".into(),
                "001".into(),
                "cab".into(),
                "bz2".into(),
                "gz".into(),
                "gzip".into(),
                "tar".into(),
                "xz".into(),
                "zst".into(),
                "lzma".into(),
            ],
            extension_regex: vec![r"^\d+$".into()],
            ext_for_open: vec!["iso".into(), "apk".into(), "wim".into(), "exe".into()],
            exclude_ext: Vec::new(),
            exclude_name: Vec::new(),
            rename_ext: Vec::new(),
            rename_name: Vec::new(),
            rename_exp: Vec::new(),
            delete_ext: Vec::new(),
            delete_name: Vec::new(),
            delete_exp: Vec::new(),
            add_args: ".zip".into(),
            open_add_args: ".zip".into(),
            unzip_name: "智能解压".into(),
            open_name: "用7-Zip打开".into(),
            add_name: "压缩".into(),
            unzip_cp_name: "手动指定代码页解压".into(),
            icon: String::new(),
            test: false,
            cmd_log: false,
            log_level: 0,
            hide_run_size: 10,
            auto_remove_pass: 0,
            dynamic_pass_sort: false,
        }
    }
}

pub fn restore_defaults(current: &Config) -> Config {
    let mut cfg = Config::default();
    cfg.zip_dir = current.zip_dir.clone();
    cfg.target_dir = current.target_dir.clone();
    cfg.passwords = current.passwords.clone();
    cfg.password_sort = current.password_sort.clone();
    cfg.last_pass = current.last_pass.clone();
    cfg
}

pub fn load_config(app_dir: &Path) -> Config {
    let mut cfg = Config::default();
    let path = app_dir.join("SmartZip.ini");
    let Ok(text) = read_ini_text(&path) else {
        return cfg;
    };
    let sections = parse_ini(&text);
    if let Some(set) = sections.get("set") {
        if let Some(v) = set.get("zipDir").or_else(|| set.get("7zipDir")) {
            cfg.zip_dir = v.clone();
        }
        if let Some(v) = set.get("targetDir") {
            cfg.target_dir = v.clone();
        }
        cfg.nesting = truthy(set.get("nesting"), true);
        cfg.nesting_multi = truthy(set.get("nestingMuilt").or_else(|| set.get("muiltNesting")), false);
        cfg.del_source = truthy(set.get("delSource"), false);
        cfg.del_when_has_pass = truthy(set.get("delWhenHasPass"), false);
        cfg.auto_add_pass = truthy(set.get("autoAddPass"), false);
        cfg.add_dir_to_pass = truthy(set.get("addDir2Pass"), false);
        cfg.open_output_dir = truthy(set.get("openOutputDir"), false);
        if let Some(v) = set.get("icon") {
            cfg.icon = v.clone();
        }
        cfg.test = truthy(set.get("test"), false);
        cfg.cmd_log = truthy(set.get("cmdLog"), false);
        cfg.dynamic_pass_sort = truthy(set.get("dynamicPassSort"), false);
        if let Some(v) = set.get("logLevel") {
            cfg.log_level = v.parse().unwrap_or(0);
        }
        if let Some(v) = set.get("hideRunSize") {
            cfg.hide_run_size = v.parse().unwrap_or(10);
        }
        if let Some(v) = set.get("autoRemovePass") {
            cfg.auto_remove_pass = v.parse().unwrap_or(0);
        }
    }
    if let Some(temp) = sections.get("temp") {
        if let Some(v) = temp.get("lastPass") {
            cfg.last_pass = v.clone();
        }
    }
    if let Some(pass) = sections.get("password") {
        let empty = HashMap::new();
        let sort = sections.get("passwordSort").unwrap_or(&empty);
        let mut items: Vec<(u32, String)> = pass
            .iter()
            .filter_map(|(k, v)| k.parse::<u32>().ok().map(|n| (n, v.clone())))
            .filter(|(_, v)| !v.is_empty())
            .collect();
        items.sort_by_key(|(n, _)| *n);
        cfg.password_sort = items
            .iter()
            .map(|(n, _)| sort.get(&n.to_string()).and_then(|v| v.trim().parse().ok()).unwrap_or(0))
            .collect();
        cfg.passwords = items.into_iter().map(|(_, v)| v).collect();
    }
    if let Some(cp) = sections.get("codepage") {
        cfg.codepages = numbered_values(cp);
    }
    if let Some(ext) = sections.get("ext") {
        let values = numbered_values(ext);
        if !values.is_empty() {
            cfg.extensions = values.into_iter().map(|s| s.to_ascii_lowercase()).collect();
        }
    }
    if let Some(exp) = sections.get("extExp") {
        let values = numbered_values(exp);
        if !values.is_empty() {
            cfg.extension_regex = values;
        }
    }
    if let Some(ext) = sections.get("extForOpen") {
        let values = numbered_values(ext);
        if !values.is_empty() {
            cfg.ext_for_open = values.into_iter().map(|s| s.to_ascii_lowercase()).collect();
        }
    }
    if let Some(sec) = sections.get("excludeExt") {
        cfg.exclude_ext = numbered_values(sec);
    }
    if let Some(sec) = sections.get("excludeName") {
        cfg.exclude_name = numbered_values(sec);
    }
    if let Some(sec) = sections.get("renameExt") {
        cfg.rename_ext = numbered_pairs(sec);
    }
    if let Some(sec) = sections.get("renameName") {
        cfg.rename_name = numbered_pairs(sec);
    }
    if let Some(sec) = sections.get("renameExp") {
        cfg.rename_exp = numbered_pairs(sec);
    }
    if let Some(sec) = sections.get("deleteExt") {
        cfg.delete_ext = numbered_values(sec);
    }
    if let Some(sec) = sections.get("deleteName") {
        cfg.delete_name = numbered_values(sec);
    }
    if let Some(sec) = sections.get("deleteExp") {
        cfg.delete_exp = numbered_values(sec);
    }
    if let Some(sec) = sections.get("7z") {
        if let Some(v) = sec.get("add") {
            cfg.add_args = v.clone();
        }
        if let Some(v) = sec.get("openAdd") {
            cfg.open_add_args = v.clone();
        }
    }
    if let Some(sec) = sections.get("menu") {
        if let Some(v) = sec.get("unZipName") {
            cfg.unzip_name = v.clone();
        }
        if let Some(v) = sec.get("openZipName") {
            cfg.open_name = v.clone();
        }
        if let Some(v) = sec.get("addZipName") {
            cfg.add_name = v.clone();
        }
        if let Some(v) = sec.get("unZipCPName") {
            cfg.unzip_cp_name = v.clone();
        }
    }
    cfg
}

enum Write {
    Keys(Vec<(String, String)>),
    Replace(Vec<(String, String)>),
}

pub fn save_config(app_dir: &Path, cfg: &Config) -> std::io::Result<()> {
    let set = kv(&[
        ("zipDir", cfg.zip_dir.clone()),
        ("icon", cfg.icon.clone()),
        ("nesting", bit(cfg.nesting)),
        ("nestingMuilt", bit(cfg.nesting_multi)),
        ("delSource", bit(cfg.del_source)),
        ("delWhenHasPass", bit(cfg.del_when_has_pass)),
        ("autoAddPass", bit(cfg.auto_add_pass)),
        ("dynamicPassSort", bit(cfg.dynamic_pass_sort)),
        ("autoRemovePass", cfg.auto_remove_pass.to_string()),
        ("targetDir", cfg.target_dir.clone()),
        ("test", bit(cfg.test)),
        ("logLevel", cfg.log_level.to_string()),
        ("cmdLog", bit(cfg.cmd_log)),
        ("openOutputDir", bit(cfg.open_output_dir)),
        ("hideRunSize", cfg.hide_run_size.to_string()),
        ("addDir2Pass", bit(cfg.add_dir_to_pass)),
    ]);
    let menu = kv(&[
        ("openZipName", cfg.open_name.clone()),
        ("unZipName", cfg.unzip_name.clone()),
        ("unZipCPName", cfg.unzip_cp_name.clone()),
        ("addZipName", cfg.add_name.clone()),
    ]);
    let seven = kv(&[
        ("openAdd", cfg.open_add_args.clone()),
        ("add", cfg.add_args.clone()),
    ]);
    let mut ops = vec![
        ("set", Write::Keys(set)),
        ("menu", Write::Keys(menu)),
        ("7z", Write::Keys(seven)),
        ("ext", Write::Replace(list(&cfg.extensions))),
        ("extExp", Write::Replace(list(&cfg.extension_regex))),
        ("extForOpen", Write::Replace(list(&cfg.ext_for_open))),
        ("renameExt", Write::Replace(pairs(&cfg.rename_ext))),
        ("renameName", Write::Replace(pairs(&cfg.rename_name))),
        ("renameExp", Write::Replace(pairs(&cfg.rename_exp))),
        ("excludeExt", Write::Replace(list(&cfg.exclude_ext))),
        ("excludeName", Write::Replace(list(&cfg.exclude_name))),
        ("deleteExp", Write::Replace(list(&cfg.delete_exp))),
    ];
    ops.extend(password_ops(cfg));
    write_sections(&app_dir.join("SmartZip.ini"), ops)
}

pub fn save_password_state(app_dir: &Path, cfg: &Config) -> std::io::Result<()> {
    write_sections(&app_dir.join("SmartZip.ini"), password_ops(cfg))
}

pub fn save_codepages(app_dir: &Path, codepages: &[String]) -> std::io::Result<()> {
    write_sections(
        &app_dir.join("SmartZip.ini"),
        vec![("codepage", Write::Replace(list(codepages)))],
    )
}

fn password_ops(cfg: &Config) -> Vec<(&'static str, Write)> {
    let counts: Vec<String> = (0..cfg.passwords.len())
        .map(|i| cfg.password_sort.get(i).copied().unwrap_or(0).to_string())
        .collect();
    let mut ops = vec![
        ("password", Write::Replace(list(&cfg.passwords))),
        ("passwordSort", Write::Replace(list(&counts))),
    ];
    if !cfg.last_pass.is_empty() {
        ops.push(("temp", Write::Keys(kv(&[("lastPass", cfg.last_pass.clone())]))));
    }
    ops
}

fn bit(v: bool) -> String {
    if v { "1".into() } else { "0".into() }
}

fn kv(items: &[(&str, String)]) -> Vec<(String, String)> {
    items.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
}

fn list(items: &[String]) -> Vec<(String, String)> {
    if items.is_empty() {
        return vec![("1".into(), String::new())];
    }
    items
        .iter()
        .enumerate()
        .map(|(i, v)| ((i + 1).to_string(), v.clone()))
        .collect()
}

fn pairs(items: &[PairRule]) -> Vec<(String, String)> {
    let joined: Vec<String> = items
        .iter()
        .map(|p| format!("{}<--->{}", p.left, p.right))
        .collect();
    list(&joined)
}

fn write_sections(path: &Path, ops: Vec<(&str, Write)>) -> std::io::Result<()> {
    let text = read_ini_text(path).unwrap_or_default();
    let mut sections: Vec<(String, Vec<String>)> = vec![(String::new(), Vec::new())];
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            sections.push((trimmed[1..trimmed.len() - 1].trim().to_string(), Vec::new()));
        } else if !trimmed.is_empty() {
            sections.last_mut().unwrap().1.push(line.to_string());
        }
    }
    for (name, op) in ops {
        let idx = match sections.iter().position(|(n, _)| n.eq_ignore_ascii_case(name)) {
            Some(i) => i,
            None => {
                sections.push((name.to_string(), Vec::new()));
                sections.len() - 1
            }
        };
        let lines = &mut sections[idx].1;
        match op {
            Write::Replace(items) => {
                *lines = items.into_iter().map(|(k, v)| format!("{k}={v}")).collect();
            }
            Write::Keys(items) => {
                for (k, v) in items {
                    let new_line = format!("{k}={v}");
                    let existing = lines.iter().position(|l| {
                        l.split_once('=')
                            .map(|(lk, _)| lk.trim().eq_ignore_ascii_case(&k))
                            .unwrap_or(false)
                    });
                    match existing {
                        Some(i) => lines[i] = new_line,
                        None => lines.push(new_line),
                    }
                }
            }
        }
    }
    let mut out = String::new();
    for (name, lines) in &sections {
        if name.is_empty() && lines.is_empty() {
            continue;
        }
        if !name.is_empty() {
            out.push('[');
            out.push_str(name);
            out.push_str("]\r\n");
        }
        for l in lines {
            out.push_str(l);
            out.push_str("\r\n");
        }
    }
    let mut bytes = vec![0xFF, 0xFE];
    for u in out.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    fs::write(path, bytes)
}

pub fn resolve_zip_dir(cfg: &Config, app_dir: &Path) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if !cfg.zip_dir.is_empty() {
        candidates.push(expand_zip_dir(&cfg.zip_dir, app_dir));
    }
    candidates.push(app_dir.join("7-zip"));
    candidates.push(app_dir.join("7-Zip"));
    candidates.push(app_dir.join("7-Zip-Zstandard"));
    candidates.push(PathBuf::from(r"C:\Tool\7-Zip-Zstandard"));
    candidates.push(PathBuf::from(r"C:\Tool\7-zip"));
    candidates.push(PathBuf::from(r"C:\Program Files\7-Zip-Zstandard"));
    candidates.push(PathBuf::from(r"C:\Program Files\7-Zip"));
    candidates.push(PathBuf::from(r"C:\Program Files (x86)\7-Zip"));
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(&local).join(r"Programs\7-Zip"));
        candidates.push(PathBuf::from(&local).join(r"Programs\7-Zip-Zstandard"));
    }
    candidates.into_iter().find(|dir| dir.join("7z.exe").is_file())
}

pub fn archive_ext_from_args(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    if let Some((ext, _)) = trimmed.split_once('"') {
        if ext.starts_with('.') {
            return ext.to_string();
        }
    }
    if trimmed.starts_with('.') {
        trimmed
            .split_whitespace()
            .next()
            .unwrap_or(".zip")
            .trim_matches('"')
            .to_string()
    } else {
        ".zip".into()
    }
}

pub fn zip_dir_has_7z(raw: &str, app_dir: &Path) -> bool {
    !raw.trim().is_empty() && expand_zip_dir(raw.trim(), app_dir).join("7z.exe").is_file()
}

fn expand_zip_dir(raw: &str, app_dir: &Path) -> PathBuf {
    let replaced = raw.replace("%SmartZipDir%", &app_dir.to_string_lossy());
    let path = PathBuf::from(replaced);
    if path.is_absolute() {
        path
    } else {
        app_dir.join(path)
    }
}

fn truthy(value: Option<&String>, default: bool) -> bool {
    match value.map(|s| s.trim()) {
        Some("1") | Some("true") | Some("True") => true,
        Some("0") | Some("false") | Some("False") => false,
        Some(_) => default,
        None => default,
    }
}

fn numbered_values(section: &HashMap<String, String>) -> Vec<String> {
    let mut items: Vec<(u32, String)> = section
        .iter()
        .filter_map(|(k, v)| k.parse::<u32>().ok().map(|n| (n, v.clone())))
        .filter(|(_, v)| !v.is_empty())
        .collect();
    items.sort_by_key(|(n, _)| *n);
    items.into_iter().map(|(_, v)| v).collect()
}

fn numbered_pairs(section: &HashMap<String, String>) -> Vec<PairRule> {
    numbered_values(section)
        .into_iter()
        .filter_map(|raw| {
            raw.split_once("<--->").map(|(left, right)| PairRule {
                left: left.to_string(),
                right: right.to_string(),
            })
        })
        .collect()
}

fn read_ini_text(path: &Path) -> std::io::Result<String> {
    let bytes = fs::read(path)?;
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }
    let start = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    Ok(String::from_utf8_lossy(&bytes[start..]).into_owned())
}

fn parse_ini(text: &str) -> HashMap<String, HashMap<String, String>> {
    let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut current = String::from("set");
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            current = line[1..line.len() - 1].trim().to_string();
            sections.entry(current.clone()).or_default();
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            sections
                .entry(current.clone())
                .or_default()
                .insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    sections
}

#[cfg(test)]
mod merge_tests {
    use super::*;

    fn temp_app(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "smartzip-ini-{label}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn save_keeps_unknown_sections_keys_and_utf16() {
        let app = temp_app("keep");
        fs::write(
            app.join("SmartZip.ini"),
            "[set]\npartSkip=1\nnesting=0\n[password]\n1=旧密码\n[unZipCheckError]\n1=Wrong password<--->1\n",
        )
        .unwrap();
        let mut cfg = load_config(&app);
        cfg.nesting = true;
        cfg.passwords = vec!["新密码".into()];
        save_config(&app, &cfg).unwrap();

        let bytes = fs::read(app.join("SmartZip.ini")).unwrap();
        assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
        let text = read_ini_text(&app.join("SmartZip.ini")).unwrap();
        assert!(text.contains("partSkip=1"), "{text}");
        assert!(text.contains("[unZipCheckError]"), "{text}");
        assert!(text.contains("Wrong password<--->1"), "{text}");
        assert!(text.contains("1=新密码"), "{text}");
        assert!(!text.contains("旧密码"), "{text}");
        let again = load_config(&app);
        assert!(again.nesting);
        assert_eq!(again.passwords, vec!["新密码".to_string()]);
    }

    #[test]
    fn restore_defaults_keeps_passwords_and_zip_dir() {
        let mut cfg = Config::default();
        cfg.zip_dir = r"C:\Tool\7-Zip-Zstandard".into();
        cfg.passwords = vec!["keep-me".into()];
        cfg.password_sort = vec![2];
        cfg.nesting_multi = true;
        cfg.del_source = true;
        let restored = restore_defaults(&cfg);
        assert_eq!(restored.zip_dir, cfg.zip_dir);
        assert_eq!(restored.passwords, cfg.passwords);
        assert_eq!(restored.password_sort, cfg.password_sort);
        assert!(!restored.nesting_multi);
        assert!(!restored.del_source);
        assert!(restored.nesting);
    }

    #[test]
    fn password_sort_counts_round_trip() {
        let app = temp_app("sort");
        let mut cfg = Config::default();
        cfg.passwords = vec!["a".into(), "b".into()];
        cfg.password_sort = vec![3, 7];
        save_config(&app, &cfg).unwrap();
        let again = load_config(&app);
        assert_eq!(again.password_sort, vec![3, 7]);
    }
}
