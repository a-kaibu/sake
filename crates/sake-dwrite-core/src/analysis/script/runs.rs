//! 文章を用字系の区切りに分ける規則 (DWRITE_SCRIPT_ANALYSIS)。
//!
//! Windows 実機 (guest/dwscr.golden、guest/dwsct*.golden) に一致する規則:
//! - 字の形の無い字 (制御文字など) の続きは、一つの区切り (用字系 1、shapes 1)。区切りを越えて用字系は伝わらない。
//! - 共通の字は、区切りの中の前の字の用字系に続き、前が無ければ次の字の用字系になる。どちらも無ければ用字系 0。
//! - 異体字の選択は、字の形の無い字の後では字の形の無い字、他 (文章の初めを含む) では共通の字。
//! - 割り当ての無い字と片方だけの代用は用字系 0 の字で、共通の字が付く。
//! - 隣り合う同じ値の区切りは一つ。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::units::character;

/// 字の分類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 字の形の無い字。
    Blank,
    /// 共通の字。
    Common,
    /// 前の字に付く字 (異体字の選択)。
    Joiner,
    /// 用字系の決まる字。
    Script(u16),
}

include!(concat!(env!("OUT_DIR"), "/script_table.rs"));

/// 文字 `point` の分類。
///
/// # 契約
/// - 後: 表の範囲の分類。無ければ用字系 0 @test(tests::a_point_has_the_kind_of_the_range_holding_it) @test(sake::guests dwsct0a::the_default_host_matches_windows)
#[must_use]
pub fn kind_of(point: u32) -> Kind {
    let after = KINDS.partition_point(|(_, last, _)| *last < point);
    match KINDS.get(after) {
        Some((first, _, kind)) if *first <= point => *kind,
        Some(_) | None => Kind::Script(0),
    }
}

/// 一つの区切り。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Run {
    /// 範囲の初めから数えた位置。
    pub position: u32,
    /// 単位の数。
    pub length: u32,
    /// 用字系の番号。
    pub script: u16,
    /// 字の形の無い区切りか。
    pub blank: bool,
}

/// 区切りの末に `length` 単位を足す。
fn add(runs: &mut Vec<Run>, script: u16, blank: bool, length: u32) {
    match runs.last_mut() {
        Some(last) if last.script == script && last.blank == blank => last.length = last.length.saturating_add(length),
        Some(last) => {
            let position = last.position.saturating_add(last.length);
            runs.push(Run { position, length, script, blank });
        }
        None => runs.push(Run { position: 0, length, script, blank }),
    }
}

/// 範囲の単位 `units` の区切り。
///
/// # 契約
/// - 後: 区切りは位置の順で隙間も重なりも無く、単位の全てを覆う。隣り合う区切りは値が違う @test(tests::runs_cover_the_text) @test(sake::guests dwscr::the_default_host_matches_windows)
#[must_use]
pub fn runs(units: &[u16]) -> Vec<Run> {
    let mut runs = Vec::new();
    // 用字系の決まらない単位の数と、区切りの中の直前の用字系。
    let mut waiting = 0_u32;
    let mut script = None;
    let mut after_blank = false;
    let mut rest = units;
    while let Some((point, width)) = character(rest) {
        rest = rest.get(width..).absent(Absent::PastEnd, &[]);
        let length = if width == 2 { 2 } else { 1 };
        let kind = match kind_of(point) {
            Kind::Joiner if after_blank => Kind::Blank,
            Kind::Joiner => Kind::Common,
            kind @ (Kind::Blank | Kind::Common | Kind::Script(_)) => kind,
        };
        after_blank = kind == Kind::Blank;
        match kind {
            Kind::Blank => {
                if waiting != 0 {
                    add(&mut runs, 0, false, waiting);
                    waiting = 0;
                }
                script = None;
                add(&mut runs, 1, true, length);
            }
            Kind::Common | Kind::Joiner => match script {
                Some(script) => add(&mut runs, script, false, length),
                None => waiting = waiting.saturating_add(length),
            },
            Kind::Script(own) => {
                script = Some(own);
                add(&mut runs, own, false, waiting.saturating_add(length));
                waiting = 0;
            }
        }
    }
    if waiting != 0 {
        add(&mut runs, 0, false, waiting);
    }
    runs
}

#[cfg(test)]
mod tests;
