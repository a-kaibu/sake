//! `SHCreateDirectory` の類が、名前から作るディレクトリの列を組み立てる計算。規則は guest/shmkdir.golden。
//!
//! 名前は `\` だけで区切る。`.` と `..` を先に畳み、区切りの位置までの名前を上から順に作る。`/` は区切りにしないので、
//! `/` を含む名前の上のディレクトリは作られない (Windows は ERROR_PATH_NOT_FOUND)。

/// `\`。
const BACKSLASH: u16 = 0x5C;
/// `.`。
const DOT: u16 = 0x2E;
/// `:`。
const COLON: u16 = 0x3A;
/// `/`。
const SLASH: u16 = 0x2F;

/// 名前の始まりの 2 単位 `first`・`second` が、相対の名前 (区切りで始まらず、ドライブも無い) のものか。
/// 空の名前 (`first` が 0) も相対。
///
/// # 契約
/// - 後: `\`・`/` で始まるか、空でなく 2 単位目が `:` のときだけ偽
#[must_use]
#[flux_rs::spec(fn(u16, u16) -> bool)]
pub const fn relative(first: u16, second: u16) -> bool {
    !(first == BACKSLASH || first == SLASH || (first != 0 && second == COLON))
}

/// 名前 `name` の `.` と `..` を畳み、終わりの区切りを除いた名前。`/` は名前の一部のまま。
///
/// # 契約
/// - 後: `.` だけの部分は無くなり、`..` は一つ前の部分と一緒に無くなる (ドライブと根は残る)
#[must_use]
pub fn canonical(name: &[u16]) -> Vec<u16> {
    let mut parts: Vec<&[u16]> = Vec::new();
    for part in name.split(|unit| *unit == BACKSLASH) {
        match part {
            [DOT] => {}
            [DOT, DOT] => {
                if parts.last().is_some_and(|last| !is_anchor(last)) {
                    parts.pop();
                }
            }
            _ => parts.push(part),
        }
    }
    while parts.len() > 1 && parts.last().is_some_and(|last| last.is_empty()) {
        parts.pop();
    }
    parts.join(&BACKSLASH)
}

/// `..` で取り除けない部分 (根の前の空の部分と、ドライブ `X:`)。
const fn is_anchor(part: &[u16]) -> bool {
    matches!(part, [] | [_, COLON])
}

/// 畳んだ名前 `name` を作る順の名前の列: 区切りの前までの名前を短い順に、最後に全体。ドライブと根だけの名前は含めない。
///
/// # 契約
/// - 後: どれも `name` の始まりで、後のものほど長く、空でなければ最後は `name`
#[must_use]
pub fn steps(name: &[u16]) -> Vec<&[u16]> {
    let mut steps = Vec::new();
    let mut end = 0;
    for part in name.split(|unit| *unit == BACKSLASH) {
        end = usize::saturating_add(end, part.len());
        if let Some(prefix) = name.get(..end)
            && !is_anchor(prefix)
            && prefix.last() != Some(&BACKSLASH)
        {
            steps.push(prefix);
        }
        end = end.saturating_add(1);
    }
    steps
}

#[cfg(test)]
mod tests;
