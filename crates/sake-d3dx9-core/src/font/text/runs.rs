//! 文字列を、d3dx9 が Uniscribe で区切る並びにする。
//!
//! 区切り (ScriptItemize) ごとに改行の性質 (ScriptBreak) を引き、語の始まりで分ける。並びの扱いは最初の文字で決まる。
//! `'\r'` は字の番号を持たず、`'\n'` とタブは空白の字の番号で幅が無い (guest/d3dxdraw.golden)。

use sake_save::Save;
use sake_usp10_core::{itemize, kinds};

/// SCRIPT_LOGATTR の fWordStop。
const WORD_STOP: u8 = 0x08;

/// 並びの扱い。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Kind {
    /// 字。
    #[default]
    Words,
    /// `'\r'` で始まる。
    Return,
    /// `'\n'` で始まる。
    Feed,
    /// タブで始まる。
    Tab,
}

/// 一つの並び。`units` は UTF-16 の位置。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Run {
    /// 扱い。
    pub kind: Kind,
    /// 最初の文字。
    pub start: usize,
    /// 終わりの次の文字。
    pub end: usize,
}

/// 文字 `unit` を測った字として並べられるか。制御文字はタブと改行だけ。
#[must_use]
pub fn drawable(unit: u16) -> bool {
    matches!(unit, 0x09 | 0x0A | 0x0D) || (unit >= 0x20 && kinds::kind_of(unit).is_some())
}

const fn kind_of(unit: u16) -> Kind {
    match unit {
        0x0D => Kind::Return,
        0x0A => Kind::Feed,
        0x09 => Kind::Tab,
        _ => Kind::Words,
    }
}

/// `units` の並び。右から左の区切りがあるか、区切りを測っていない文字があれば `None`。
///
/// # 契約
/// - 後: 並びは文字列を順に隙間なく覆う @test(the_runs_cover_the_text_in_order)
#[must_use]
pub fn split(units: &[u16]) -> Option<Vec<Run>> {
    let items = itemize::divided(units, itemize::mode_of(units, 0, 0))?;
    let mut runs: Vec<Run> = Vec::new();
    let mut ends = items.iter().skip(1).map(|item| item.at).chain([units.len()]);
    for item in &items {
        if item.level % 2 != 0 {
            return None;
        }
        let end = ends.next()?;
        let part = units.get(item.at..end)?;
        let breaks = kinds::breaks(part)?;
        let mut start = item.at;
        for (at, (unit, attribute)) in (item.at..).zip(part.iter().zip(&breaks)) {
            if at != item.at && attribute & WORD_STOP == 0 {
                continue;
            }
            if let Some(last) = runs.last_mut().filter(|_| at != item.at) {
                last.end = at;
            }
            start = at;
            runs.push(Run { kind: kind_of(*unit), start, end });
        }
        if let Some(last) = runs.last_mut() {
            last.end = end.max(start);
        }
    }
    Some(runs)
}
