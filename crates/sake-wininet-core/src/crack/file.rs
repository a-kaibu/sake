//! `file:` の URL の道をファイルの名前にする規則 (InternetCrackUrl がバッファに書くとき)。

use super::escape;
use sake_num::{Absent, OrAbsent as _};

/// `\`。
const BACK: u16 = 0x5C;
/// `/`。
const SLASH: u16 = 0x2F;

/// ドライブ (英字と `:` か `|`) で始まるか。
fn drive(units: &[u16]) -> bool {
    matches!(*units, [letter, mark, ..] if u8::try_from(letter).is_ok_and(|c| c.is_ascii_alphabetic()) && (mark == u16::from(b':') || mark == u16::from(b'|')))
}

/// `localhost` (大文字小文字は問わない) の後が `/` か終わりなら、その後。
fn after_localhost(units: &[u16]) -> Option<&[u16]> {
    let name = units.get(..9)?;
    let rest = units.get(9..)?;
    let same = name.iter().zip(b"localhost").all(|(&unit, &want)| u8::try_from(unit).is_ok_and(|c| c.eq_ignore_ascii_case(&want)));
    (same && rest.first().is_none_or(|&unit| unit == SLASH)).then_some(rest)
}

/// 先頭の `/` の数に従って、道の形 (ドライブの名前・`\\ホスト\…`・`\…`) にする前の並び。
fn shaped(source: &[u16]) -> Vec<u16> {
    let slashes = source.iter().take_while(|&&unit| unit == SLASH).count();
    let rest = source.get(slashes..).absent(Absent::PastEnd, &[]);
    match slashes {
        0 if drive(source) => source.to_vec(),
        0 => match after_localhost(source) {
            Some(rest) => shaped(rest),
            None if source.is_empty() => Vec::new(),
            None => [&[SLASH, SLASH], source].concat(),
        },
        1 | 2 if rest.is_empty() => Vec::new(),
        1 if drive(rest) => rest.to_vec(),
        1 | 2 => source.to_vec(),
        3 => source.get(1..).absent(Absent::PastEnd, &[]).to_vec(),
        4 => source.get(2..).absent(Absent::PastEnd, &[]).to_vec(),
        _ => [&[SLASH], rest].concat(),
    }
}

/// `source` (`file://` の後) のファイルの名前。何も残らないなら `None`。
///
/// 最初の `?` から先は名前でない (`#` は名前に残る)。ドライブの `|` は `:`、`/` は `\` にしてから、`%XX` を一文字ずつに戻す。
///
/// # 契約
/// - 後: 上の通り @test(file_names_have_no_forward_slashes_from_the_url)
#[must_use]
pub fn name(source: &[u16]) -> Option<Vec<u16>> {
    let kept = source.split(|&unit| unit == u16::from(b'?')).next().absent(Absent::Empty, &[]);
    let mut path = shaped(kept);
    if drive(&path)
        && let Some(mark) = path.get_mut(1)
    {
        *mark = u16::from(b':');
    }
    for unit in &mut path {
        if *unit == SLASH {
            *unit = BACK;
        }
    }
    let mut out = escape::lenient(&path);
    if let Some(zero) = out.iter().position(|&unit| unit == 0) {
        out.truncate(zero);
    }
    (!out.is_empty()).then_some(out)
}
