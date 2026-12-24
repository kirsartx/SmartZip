use crate::ini::Config;

pub fn format_clipboard(text: &str) -> Option<String> {
    let joined: String = text.chars().filter(|c| *c != '\r' && *c != '\n').collect();
    let trimmed = joined.trim();
    if trimmed.is_empty() || trimmed.chars().count() >= 100 {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn library_order(cfg: &Config) -> Vec<usize> {
    let mut order: Vec<usize> = (0..cfg.passwords.len()).collect();
    if cfg.dynamic_pass_sort {
        order.sort_by_key(|&i| std::cmp::Reverse(cfg.password_sort.get(i).copied().unwrap_or(0)));
    }
    order
}

pub fn candidates(cfg: &Config, clipboard: Option<&str>, folder_name: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |value: &str| {
        let v = value.trim();
        if !v.is_empty() && !out.iter().any(|x| x == v) {
            out.push(v.to_string());
        }
    };
    push(&cfg.last_pass);
    if let Some(clip) = clipboard.and_then(format_clipboard) {
        push(&clip);
    }
    for i in library_order(cfg) {
        push(&cfg.passwords[i]);
    }
    if let Some(name) = folder_name {
        push(name);
    }
    out
}

pub fn mask_password(password: &str) -> String {
    "•".repeat(password.chars().count().max(1))
}

pub fn filter_passwords(list: &[String], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    list.iter()
        .enumerate()
        .filter(|(_, item)| q.is_empty() || item.to_lowercase().contains(&q))
        .map(|(i, _)| i)
        .collect()
}

pub fn move_password(list: &mut [String], index: usize, delta: isize) {
    if list.is_empty() {
        return;
    }
    let dest = index as isize + delta;
    if dest < 0 || dest >= list.len() as isize {
        return;
    }
    list.swap(index, dest as usize);
}

pub fn remove_passwords(list: &mut Vec<String>, indices: &[usize]) {
    let mut order = indices.to_vec();
    order.sort_unstable();
    order.dedup();
    for idx in order.into_iter().rev() {
        if idx < list.len() {
            list.remove(idx);
        }
    }
}

pub fn record_success(cfg: &mut Config, password: &str, remember: bool) {
    if password.is_empty() {
        return;
    }
    cfg.last_pass = password.to_string();
    cfg.password_sort.resize(cfg.passwords.len(), 0);
    if let Some(pos) = cfg.passwords.iter().position(|p| p == password) {
        cfg.password_sort[pos] += 1;
    } else if remember || cfg.auto_add_pass {
        cfg.passwords.push(password.to_string());
        cfg.password_sort.push(1);
    }
    if cfg.dynamic_pass_sort {
        let order = library_order(cfg);
        cfg.passwords = order.iter().map(|&i| cfg.passwords[i].clone()).collect();
        cfg.password_sort = order.iter().map(|&i| cfg.password_sort[i]).collect();
    }
    let limit = cfg.auto_remove_pass as usize;
    if limit > 0 && (cfg.dynamic_pass_sort || cfg.auto_add_pass) && cfg.passwords.len() > limit {
        cfg.passwords.truncate(limit);
        cfg.password_sort.truncate(limit);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::Config;

    fn cfg_with(passwords: &[&str], counts: &[u32]) -> Config {
        let mut cfg = Config::default();
        cfg.passwords = passwords.iter().map(|s| s.to_string()).collect();
        cfg.password_sort = counts.to_vec();
        cfg
    }

    #[test]
    fn password_list_helpers_mask_filter_move_and_delete() {
        assert_eq!(mask_password("secret"), "••••••");
        let list = vec!["alpha".into(), "beta".into(), "gamma".into()];
        assert_eq!(filter_passwords(&list, "et"), vec![1]);
        let mut moved = list.clone();
        move_password(&mut moved, 2, -1);
        assert_eq!(moved, vec!["alpha", "gamma", "beta"]);
        remove_passwords(&mut moved, &[0, 2]);
        assert_eq!(moved, vec!["gamma"]);
    }

    #[test]
    fn clipboard_text_is_trimmed_and_long_text_ignored() {
        assert_eq!(format_clipboard("  pass\r\n"), Some("pass".to_string()));
        assert_eq!(format_clipboard(&"x".repeat(100)), None);
        assert_eq!(format_clipboard("   "), None);
    }

    #[test]
    fn candidates_put_last_and_clipboard_first_without_duplicates() {
        let mut cfg = cfg_with(&["a", "b", "c"], &[0, 0, 0]);
        cfg.last_pass = "b".into();
        let got = candidates(&cfg, Some("clip"), None);
        assert_eq!(got, vec!["b", "clip", "a", "c"]);
    }

    #[test]
    fn dynamic_sort_orders_library_by_usage() {
        let mut cfg = cfg_with(&["a", "b", "c"], &[1, 5, 3]);
        cfg.dynamic_pass_sort = true;
        assert_eq!(candidates(&cfg, None, None), vec!["b", "c", "a"]);
    }

    #[test]
    fn success_updates_last_pass_count_and_order() {
        let mut cfg = cfg_with(&["a", "b"], &[2, 2]);
        cfg.dynamic_pass_sort = true;
        record_success(&mut cfg, "b", false);
        assert_eq!(cfg.last_pass, "b");
        assert_eq!(cfg.passwords, vec!["b", "a"]);
        assert_eq!(cfg.password_sort, vec![3, 2]);
    }

    #[test]
    fn new_password_added_only_when_remembered_or_auto_add() {
        let mut cfg = cfg_with(&["a"], &[0]);
        record_success(&mut cfg, "typed", false);
        assert_eq!(cfg.passwords, vec!["a"]);
        record_success(&mut cfg, "typed", true);
        assert_eq!(cfg.passwords, vec!["a", "typed"]);
        cfg.auto_add_pass = true;
        record_success(&mut cfg, "auto", false);
        assert!(cfg.passwords.contains(&"auto".to_string()));
    }

    #[test]
    fn auto_remove_keeps_most_used_passwords() {
        let mut cfg = cfg_with(&["a", "b", "c"], &[9, 1, 5]);
        cfg.dynamic_pass_sort = true;
        cfg.auto_remove_pass = 2;
        record_success(&mut cfg, "a", false);
        assert_eq!(cfg.passwords, vec!["a", "c"]);
        assert_eq!(cfg.password_sort, vec![10, 5]);
    }
}
