//! バイトの列を UTF-16 の単位へ一文字ずつ変える。

use crate::codepage::cp932::{self, Invalid};
use crate::codepage::western::{self, western_unit};
use crate::codepage::CodePage;
use crate::counts::Room;
use sake_winapi::guest::Short;

/// 一文字ずつ書いた結果。
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Written {
    /// 全てを書けた (または大きさを問われて、要る数を数えた)。
    Done(Short<u16>),
    /// 変換できない列で止まった (書いた分)。
    Untranslatable(Short<u16>),
    /// 入れ物が足りずに止まった (書いた分)。
    Short(Short<u16>),
}

/// MultiByteToWideChar のフラグの意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Decoding {
    /// 変換できない列の扱い (MB_ERR_INVALID_CHARS)。
    pub(super) invalid: Invalid,
    /// 濁点・半濁点などの付いた文字を二つに分ける (MB_COMPOSITE)。
    pub(super) composite: bool,
}

/// コードページ `page` の列を、`capacity` 個 (`None` なら大きさを問う) の入れ物へ一文字ずつ変換する。
///
/// 実機の順: 入れ物が埋まっていて列が残っていれば、次の文字を読む前に足りない (その文字が変換
/// できなくても)。MB_COMPOSITE で二つに分けた文字が入れ物の境目にかかると、入る方だけを書き、
/// それが列の最後の文字なら成功する。最後でないときは、1252 は足りず、932 は実機の結果を測っていないので `None`。
///
/// # 契約
/// - 拒む: MB_COMPOSITE で分けた 932 の文字が、列の途中で入れ物の境目にかかるなら `None`
/// - 後: 実機と同じ順 (入れ物が埋まって列が残れば次の文字を読む前に足りない、変換できない列で止まる) で書いた文字と止まった理由 @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests western::the_default_host_matches_windows)
pub(super) fn decode_into(bytes: &[u8], page: CodePage, how: Decoding, capacity: Option<usize>) -> Option<Written> {
    let mut out = Short::new();
    let mut rest = bytes;
    // 残りの切れ端の型紙 (`[first, tail @ ..]`) は Flux が扱えないので、`split_first` で分ける。
    while let Some((first, tail)) = rest.split_first() {
        let room = capacity.map(|room| Room { capacity: room, used: out.len() }.left());
        if room == Some(0) {
            return Some(Written::Short(out));
        }
        let (unit, next, split) = match page {
            CodePage::Western => {
                let unit = western_unit(*first);
                (unit, tail, western::decompose(unit))
            }
            CodePage::Japanese => {
                let Ok((unit, next)) = cp932::decode_one(*first, tail, how.invalid) else { return Some(Written::Untranslatable(out)) };
                (unit, next, cp932::decompose(unit))
            }
        };
        let own = [unit];
        let parts: &[u16] = match &split {
            Some(parts) if how.composite => &parts[..],
            Some(_) | None => &own,
        };
        match room {
            Some(room) if room < parts.len() => {
                out.extend(parts.iter().copied().take(room));
                if !next.is_empty() {
                    return (page == CodePage::Western).then_some(Written::Short(out));
                }
            }
            Some(_) | None => out.extend_from_slice(parts),
        }
        rest = next;
    }
    Some(Written::Done(out))
}
