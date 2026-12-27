//! MCI の命令の語の後ろに付く指定を読む。

use sake_num::{Absent, OrAbsent};
use crate::code::Code;
use super::*;

/// 測った capability の項目。
pub(super) const CAPABILITIES: [(&str, u32); 7] = [
    ("can record", 1),
    ("has audio", 2),
    ("has video", 3),
    ("device type", 4),
    ("uses files", 5),
    ("compound device", 6),
    ("can play", 8),
];

/// 測った status の項目。
pub(super) const STATUSES: [(&str, u32); 11] = [
    ("length", 1),
    ("position", 2),
    ("number of tracks", 3),
    ("mode", 4),
    ("media present", 5),
    ("time format", 6),
    ("ready", 7),
    ("current track", 8),
    ("channels", 0x4002),
    ("samplespersec", 0x4003),
    ("bitspersample", 0x4006),
];

/// Windows が知らない語として答えた status の項目 (測ったもの)。
pub(super) const NOT_STATUSES: [&str; 2] = ["volume", "bogus"];

/// status の旗の語を読む。
///
/// # 契約
/// - 拒む: Windows が知らない項目は MCIERR_BAD_CONSTANT、測っていない語は `Unmeasured`
/// - 後: 項目の番号と対象 @test(the_words_of_a_command_are_read) @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn status(flags: &[&str]) -> Result<Order, Wrong> {
    let before = flags.len().saturating_sub(2);
    let (item, track) = if flags.first() == Some(&"start") {
        (flags.get(1..).absent(Absent::PastEnd, &[]), Track::Start)
    } else if before > 0 && flags.get(before) == Some(&"track") {
        let at = number(flags.last().copied().absent(Absent::Empty, ""))?;
        (flags.get(..before).absent(Absent::PastEnd, &[]), Track::Number(at))
    } else {
        (flags, Track::Whole)
    };
    let text = item.join(" ");
    if let Some((_, item)) = STATUSES.iter().find(|(known, _)| *known == text) {
        return Ok(Order::Status(*item, track));
    }
    Err(if NOT_STATUSES.contains(&text.as_str()) { Wrong::Code(Code::BadConstant) } else { Wrong::Unmeasured })
}

/// play の旗の語を読む。
///
/// # 契約
/// - 拒む: 知らない旗は MCIERR_UNRECOGNIZED_KEYWORD、数でない値は `Unmeasured`
/// - 後: from と to の値 @test(the_words_of_a_command_are_read)
pub(super) fn reach(flags: &[&str]) -> Result<Reach, Wrong> {
    let mut reach = Reach::default();
    for pair in flags.chunks(2) {
        match pair {
            ["from", at] => reach.from = Some(number(at)?),
            ["to", at] => reach.to = Some(number(at)?),
            _ => return Err(Wrong::Code(Code::UnrecognizedKeyword)),
        }
    }
    Ok(reach)
}

/// open の旗の語を読む。
///
/// # 契約
/// - 拒む: type と alias の他の語は `Unmeasured`
/// - 後: 装置の種類と別名 (元の大文字と小文字のまま) @test(the_words_of_a_command_are_read)
pub(super) fn opening(flags: &[&str], words: &[String]) -> Result<Opening, Wrong> {
    let mut opening = Opening::default();
    for (pair, value) in flags.chunks(2).zip(words.chunks(2)) {
        match (pair, value) {
            (["type", _], [_, kind]) => opening.kind = Some(kind.clone()),
            (["alias", _], [_, alias]) => opening.alias = Some(alias.clone()),
            _ => return Err(Wrong::Unmeasured),
        }
    }
    Ok(opening)
}

/// 十進の数の語を読む。
///
/// # 契約
/// - 拒む: 32 ビットの符号無しの十進の数でなければ `Unmeasured`
/// - 後: 数 @test(the_words_of_a_command_are_read)
pub(super) fn number(word: &str) -> Result<u32, Wrong> {
    word.parse().map_err(|_| Wrong::Unmeasured)
}
