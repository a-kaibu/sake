//! `SHCreateDirectory` の類が、一度で作れない名前から作るディレクトリの列を組み立てる計算。規則は guest/shmkdir.golden。
//!
//! まず名前の全体を作り、長すぎる以外で失敗したら `\` の位置までの名前を上から順に作る。順に作る名前は畳まないので、`a\..\b` は
//! `a` も作る。`/` は区切りにしないので、`/` を含む名前の上のディレクトリは作られない。

/// `\`。
const BACKSLASH: u16 = 0x5C;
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

/// 名前 `name` を順に作る名前の列: 区切りの前までの名前を短い順に、最後に終わりの区切りを除いた全体。ドライブと
/// 根だけの名前は含めない。
///
/// # 契約
/// - 後: どれも `name` の始まりで区切りで終わらず、後のものほど長い
#[must_use]
pub fn steps(name: &[u16]) -> Vec<&[u16]> {
    let mut steps = Vec::new();
    let mut end = 0;
    for part in name.split(|unit| *unit == BACKSLASH) {
        end = usize::saturating_add(end, part.len());
        if let Some(prefix) = name.get(..end)
            && !part.is_empty()
            && !matches!(prefix, [_, COLON])
        {
            steps.push(prefix);
        }
        end = end.saturating_add(1);
    }
    steps
}

#[cfg(test)]
mod tests;
