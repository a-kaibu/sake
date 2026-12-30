//! 項目を作る名前の読み方。

/// `::{20D04FE0-3AEA-1069-A2D8-08002B30309D}` (PC)。
pub const COMPUTER: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
use crate::is_word;

/// MAX_PATH (終わりの 0 を含む)。
const MAX_PATH: usize = 260;

/// 名前の誤りの答え: HRESULT と最後のエラー (`None` は変えない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Malformed {
    /// HRESULT。
    pub result: u32,
    /// 最後のエラーの番号。
    pub error: Option<u32>,
}

/// 名前の読み取りの結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parsed {
    /// PC。
    Computer,
    /// C: の根。
    Drive,
    /// C: の下の道筋。根からの名前 (一つ以上)。
    Below(Vec<Vec<u16>>),
    /// ドライブの無い名前。区切りを含むか (`nested`)。デスクトップに無ければ、無いファイルか道筋。
    Relative {
        /// 区切りを含む。
        nested: bool,
        /// 名前 (区切りで分けたもの)。
        parts: Vec<Vec<u16>>,
    },
    /// 無いドライブ。
    NoDrive,
    /// 誤った名前。
    Malformed(Malformed),
    /// 測っていない形の名前。
    Unmeasured,
}

/// `.`・`..` の部分と `*`・`?` の名前の後の最後のエラー (ERROR_MORE_DATA)。
const MORE_DATA: u32 = 234;

/// E_INVALIDARG の誤り。
const fn refused(error: Option<u32>) -> Parsed {
    Parsed::Malformed(Malformed { result: super::E_INVALIDARG, error })
}

/// 単位 `unit` が ASCII の英字か。
fn letter(unit: u16) -> bool {
    u8::try_from(unit).is_ok_and(|byte| byte.is_ascii_alphabetic())
}

/// 単位 `unit` が ASCII の文字 `byte` か。
fn is(unit: u16, byte: u8) -> bool {
    unit == u16::from(byte)
}

/// 単位の名前 `name` が `url:` の形か (ドライブの文字の一つだけの名前は除く)。
fn is_url(name: &[u16]) -> bool {
    let scheme = name.iter().take_while(|&&unit| letter(unit)).count();
    scheme > 1 && name.get(scheme).is_some_and(|&unit| is(unit, b':'))
}

/// 区切り `\` で分けた名前の列。
fn split(rest: &[u16]) -> Vec<Vec<u16>> {
    let mut parts = Vec::new();
    let mut part = Vec::new();
    for &unit in rest {
        if is(unit, b'\\') {
            parts.push(std::mem::take(&mut part));
        } else {
            part.push(unit);
        }
    }
    parts.push(part);
    parts
}

/// 名前 `name` (終わりの 0 を含まない) を読む。
///
/// # 契約
/// - 後: 空と PC の名前は PC。`/` を含めば最後のエラー 1008、`.`・`..` の部分と `*`・`?` は ERROR_MORE_DATA の E_INVALIDARG。末尾の `\` と
///   末尾の名前の `.` は除く。C: の他のドライブは無い @test(tests::names_are_read_as_windows_reads_them)
#[must_use]
pub fn parse(name: &[u16]) -> Parsed {
    if name.is_empty() || is_word(name, COMPUTER) {
        return Parsed::Computer;
    }
    if is_url(name) || name.len() >= MAX_PATH || name.first().is_some_and(|&unit| is(unit, b'\\') || is(unit, b':')) {
        return Parsed::Unmeasured;
    }
    if name.iter().any(|&unit| is(unit, b'<') || is(unit, b'>') || is(unit, b'"') || is(unit, b'|') || unit < 0x20) {
        return Parsed::Unmeasured;
    }
    if name.iter().any(|&unit| is(unit, b'/')) {
        return refused(Some(1008));
    }
    if name.iter().any(|&unit| is(unit, b'*') || is(unit, b'?')) {
        return refused(Some(MORE_DATA));
    }
    let (drive, rest) = drive_prefix(name);
    if drive.is_some() && rest.first().is_some_and(|&unit| !is(unit, b'\\')) {
        return Parsed::Unmeasured;
    }
    let rest = match (drive, rest.split_first()) {
        (Some(_), Some((_, after))) => after,
        _ => rest,
    };
    let mut parts = split(rest);
    if parts.last().is_some_and(Vec::is_empty) {
        parts.pop();
    }
    if parts.iter().any(|part| is_word(part, ".") || is_word(part, "..")) {
        return refused(Some(MORE_DATA));
    }
    if parts.iter().any(|part| part.is_empty() || part.last().is_some_and(|&unit| is(unit, b' ') || is(unit, b':')) || part.iter().any(|&unit| is(unit, b':'))) {
        return Parsed::Unmeasured;
    }
    if let Some(last) = parts.last_mut() {
        while last.last().is_some_and(|&unit| is(unit, b'.')) {
            last.pop();
        }
        if last.is_empty() {
            return Parsed::Unmeasured;
        }
    }
    let nested = parts.len() > 1;
    match drive {
        None => Parsed::Relative { nested, parts },
        Some(letter) if !is_word(&[letter], "C") => Parsed::NoDrive,
        Some(_) if parts.is_empty() => Parsed::Drive,
        Some(_) => Parsed::Below(parts),
    }
}

/// 先頭の `文字:` と、その後。
fn drive_prefix(name: &[u16]) -> (Option<u16>, &[u16]) {
    if let Some((&first, after)) = name.split_first()
        && let Some((&colon, rest)) = after.split_first()
        && letter(first)
        && is(colon, b':')
    {
        return (Some(first), rest);
    }
    (None, name)
}
