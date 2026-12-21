#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Ok,
    NeedPassword,
    WrongPassword,
    NotArchive,
    Other,
}

pub fn classify(code: i32, text: &str) -> Status {
    let lower = text.to_ascii_lowercase();
    if lower.contains("wrong password")
        || lower.contains("cannot open encrypted archive")
        || lower.contains("data error in encrypted file")
    {
        return Status::WrongPassword;
    }
    if lower.contains("enter password") || lower.contains("can not open encrypted") {
        return Status::NeedPassword;
    }
    if lower.contains("is not archive")
        || lower.contains("cannot open the file as archive")
        || lower.contains("is not supported archive")
    {
        return Status::NotArchive;
    }
    if code == 0 || lower.contains("everything is ok") {
        return Status::Ok;
    }
    if code == 2 && (lower.contains("encrypted") || lower.contains("password")) {
        return Status::NeedPassword;
    }
    Status::Other
}

pub fn describe_failure(code: i32, text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let has = |needle: &str| lower.contains(needle);
    let reason = if has("wrong password") || has("cannot open encrypted archive") {
        "密码错误"
    } else if has("crc failed") || has("data error") {
        "数据损坏（CRC 校验失败）"
    } else if has("unexpected end of archive") {
        "文件不完整，可能没有下载完"
    } else if has("headers error") {
        "文件头损坏"
    } else if has("cannot open the file as archive") || has("is not archive") || has("is not supported archive") {
        "不是压缩包，或格式不受支持"
    } else if has("not enough space") {
        "磁盘空间不足"
    } else if has("unsupported method") {
        "不支持的压缩方式"
    } else if has("missing volume") || has("cannot find volume") {
        "缺少分卷"
    } else if has("enter password") {
        "需要密码"
    } else {
        return format!("解压失败（7-Zip 退出码 {code}）");
    };
    reason.to_string()
}

pub fn looks_like_password_failure(code: i32, text: &str) -> bool {
    matches!(
        classify(code, text),
        Status::NeedPassword | Status::WrongPassword
    )
}

#[cfg(test)]
mod describe_tests {
    use super::*;

    #[test]
    fn explains_common_7zip_failures_in_chinese() {
        assert_eq!(describe_failure(2, "ERROR: CRC Failed : a.txt"), "数据损坏（CRC 校验失败）");
        assert_eq!(describe_failure(2, "Unexpected end of archive"), "文件不完整，可能没有下载完");
        assert_eq!(describe_failure(2, "ERROR: Headers Error"), "文件头损坏");
        assert_eq!(describe_failure(2, "Cannot open the file as archive"), "不是压缩包，或格式不受支持");
        assert_eq!(describe_failure(2, "Wrong password"), "密码错误");
        assert_eq!(describe_failure(8, "There is not enough space on the disk"), "磁盘空间不足");
        assert_eq!(describe_failure(7, "Unknown switch"), "解压失败（7-Zip 退出码 7）");
    }
}
