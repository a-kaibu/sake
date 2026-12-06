//! 記録のテキストの `list` の行 (ディレクトリの中を並べたやり取り)。

use core::fmt::Write as _;

use super::{Event, ReplayError, Words, error, hex};
use crate::host::{Listed, ListedKind, StorageError};

/// `list` の行: `list <道筋> ok <数> <名前> <file <長さ>|dir>…`、`list <道筋> err <失敗>`。
///
/// # 契約
/// - 前: なし
/// - 後: 道筋 `path` (書いた形) と答えの一行。`read` で読むと同じ答えに戻る @test(sake::trace the_text_format_is_refused_line_by_line)
pub(super) fn line(path: &str, result: &Result<Vec<Listed>, StorageError>) -> String {
    let listed = match result {
        Ok(listed) => listed,
        Err(e) => return format!("list {path} err {}", error(*e)),
    };
    let mut text = format!("list {path} ok {}", listed.len());
    for entry in listed {
        text.push(' ');
        text.push_str(&hex(entry.name.as_bytes()));
        match entry.kind {
            ListedKind::File { len } => {
                let _ = write!(text, " file {len}");
            }
            ListedKind::Directory => text.push_str(" dir"),
        }
    }
    text
}

/// `list` の後ろの語を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 形の違う中身 (ok か err でない、数と並びの食い違い、UTF-8 でない名前、file か dir でない種類) は `Format`
/// - 後: `line` の書いた行のやり取り @test(sake::trace the_text_format_is_refused_line_by_line)
/// - 変える: words
/// - 失敗: 変えうる words — 読んだ語の位置まで進む
pub(super) fn read(words: &mut Words<'_>) -> Result<Event, ReplayError> {
    let path = words.path()?;
    let result = match words.word()? {
        "ok" => {
            let count = words.u64()?;
            let mut listed = Vec::new();
            for _ in 0..count {
                let name = String::from_utf8(words.hex()?).map_err(|_| words.bad("UTF-8 の名前"))?;
                let kind = match words.word()? {
                    "file" => ListedKind::File { len: words.u64()? },
                    "dir" => ListedKind::Directory,
                    _ => return Err(words.bad("file か dir")),
                };
                listed.push(Listed { name, kind });
            }
            Ok(listed)
        }
        "err" => Err(words.error()?),
        _ => return Err(words.bad("ok か err")),
    };
    Ok(Event::List { path, result })
}
