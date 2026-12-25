//! 記録のテキストの `relocate` の行 (名前を移す・写すやり取り)。

use super::{Event, ReplayError, Words, error};
use crate::host::{Relocate, Relocation, StorageError};

/// 移すか写すかの名前 (move, copy, reserve) と、置き換えるかの名前 (replace, keep)。
///
/// # 契約
/// - 後: 移し方ごとに異なる二語 @test(sake::trace the_text_format_is_refused_line_by_line)
const fn words(how: Relocation) -> (&'static str, &'static str) {
    let kind = match how.how {
        Relocate::Move => "move",
        Relocate::Copy => "copy",
        Relocate::Reserve => "reserve",
    };
    (kind, if how.replace { "replace" } else { "keep" })
}

/// `relocate` の行: `relocate <元> <先> <move|copy|reserve> <replace|keep> ok <長さ>`、`… err <失敗>`。
///
/// # 契約
/// - 後: 道筋 `from`・`to` (書いた形) と移し方と答えの一行。`read` で読むと同じやり取りに戻る @test(sake::trace the_text_format_is_refused_line_by_line)
///
/// 篩型で絞らない: 長さはどの値でも (書くだけ)
pub(super) fn line(from: &str, to: &str, how: Relocation, result: &Result<u64, StorageError>) -> String {
    let (kind, replace) = words(how);
    match result {
        Ok(len) => format!("relocate {from} {to} {kind} {replace} ok {len}"),
        Err(e) => format!("relocate {from} {to} {kind} {replace} err {}", error(*e)),
    }
}

/// `relocate` の後ろの語を読む。
///
/// # 契約
/// - 拒む: 形の違う中身 (move か copy か reserve でない、replace か keep でない、ok か err でない) は `Format`
/// - 後: `line` の書いた行のやり取り @test(sake::trace the_text_format_is_refused_line_by_line)
/// - 変える: words
/// - 失敗: 変えうる words — 読んだ語の位置まで進む
pub(super) fn read(words: &mut Words<'_>) -> Result<Event, ReplayError> {
    let from = words.path()?;
    let to = words.path()?;
    let how = match words.word()? {
        "move" => Relocate::Move,
        "copy" => Relocate::Copy,
        "reserve" => Relocate::Reserve,
        _ => return Err(words.bad("move か copy か reserve")),
    };
    let replace = match words.word()? {
        "replace" => true,
        "keep" => false,
        _ => return Err(words.bad("replace か keep")),
    };
    let result = match words.word()? {
        "ok" => Ok(words.u64()?),
        "err" => Err(words.error()?),
        _ => return Err(words.bad("ok か err")),
    };
    Ok(Event::Relocate { from, to, how: Relocation { how, replace }, result })
}
