//! 互換の設定の文字の読み書き。

use super::*;

/// 読んでいる途中の節。
pub(super) enum Section {
    None,
    Target,
    Workaround,
}

/// 回避策の欄 (読んでいる途中)。
#[derive(Default)]
pub(super) struct Fields {
    pub(super) setting: Option<String>,
    pub(super) value: Option<String>,
    pub(super) reason: Option<String>,
    pub(super) condition: Option<String>,
    pub(super) verified: Option<String>,
    pub(super) line: usize,
}

/// `"..."` の中身 (`\"` と `\\` だけを戻す)。
pub(super) fn string(text: &str) -> Option<String> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next()? {
                escaped @ ('"' | '\\') => out.push(escaped),
                _other => return None,
            },
            '"' => return None,
            other => out.push(other),
        }
    }
    Some(out)
}

/// 文字列を形の `"..."` にする。
pub(super) fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        if matches!(c, '"' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// 32 バイトの値。
pub(super) fn hex(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 || !bytes.iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b)) {
        return None;
    }
    let mut out = [0u8; 32];
    for (byte, pair) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *byte = u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

impl Fields {
    /// 回避策。
    pub(super) fn finish(self) -> Result<Workaround, CompatError> {
        let missing = CompatError { line: self.line, reason: "回避策に setting・value・reason・condition・verified の全てが要る" };
        let (Some(setting), Some(value), Some(reason), Some(condition), Some(verified)) = (self.setting, self.value, self.reason, self.condition, self.verified) else {
            return Err(missing);
        };
        let setting = Setting::from_names(&setting, &value).ok_or(CompatError { line: self.line, reason: "知らない設定か値" })?;
        Ok(Workaround { setting, reason, condition, verified })
    }
}
