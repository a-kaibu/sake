//! 押している間の状態と、親へ知らせる符号。

use kome::Instant;
use sake_geom::Point;
use sake_save::Save;

use crate::scroll::Range;

use super::Part;

/// ScrollBar のコントロールの覚え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// 範囲・ページ・位置。
    pub range: Range,
    /// 押している所。
    pub press: Option<Press>,
    /// 押した形のまま残っている部分。
    pub left: Left,
}

impl Held {
    /// 作ったばかりの棒: 範囲も位置も 0 (Windows 実機 guest/scrollctl.golden)。
    pub const NEW: Held = Held { range: Range { min: 0, max: 0, page: 0, pos: 0 }, press: None, left: Left { less: false, more: false, page: None } };
}

/// 左ボタンで押している所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Press {
    /// 部分。
    pub part: Part,
    /// ボタンを実際に押しているか (投函した WM_LBUTTONDOWN なら偽)。
    pub real: bool,
    /// つまみの中の、押した点のつまみの始めからの距離。
    pub grab: i32,
    /// つまみを動かしている位置 (nTrackPos)。
    pub track: i32,
    /// 矢印や溝の上に指す点があるか (外へ出ると押した形を戻す)。
    pub over: bool,
    /// 指している点 (クライアント座標)。
    pub at: Point<i32>,
    /// 次に知らせを繰り返す時刻 (矢印と溝)。
    pub due: Instant,
}

/// 押した形のまま残っている部分。投函した WM_LBUTTONUP で終えた押しは、Windows が押した形を描き戻さない
/// (guest/scrollmsg.golden の up.plain・page.drawn)。位置だけの描き直しは矢印を残し、WM_PAINT は全部を戻す。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Left {
    /// 手前の矢印。
    pub less: bool,
    /// 先の矢印。
    pub more: bool,
    /// 反転したままの溝。
    pub page: Option<Part>,
}

impl Left {
    /// 部分 `part` の押しを終えた後。`real` の押しは描き戻すので残らず、他は残る。
    #[must_use]
    pub const fn released(self, part: Part, real: bool) -> Left {
        match part {
            Part::Less => Left { less: !real, ..self },
            Part::More => Left { more: !real, ..self },
            Part::PageLess | Part::PageMore => Left { page: if real { None } else { Some(part) }, ..self },
            Part::Thumb => self,
        }
    }

    /// 棒を描き直した後。`whole` (WM_PAINT) は全部が、位置だけの描き直しは溝が元に戻る。
    #[must_use]
    pub const fn redrawn(self, whole: bool) -> Left {
        if whole { Left { less: false, more: false, page: None } } else { Left { page: None, ..self } }
    }

    /// 押した形で描く部分。
    pub fn parts(self) -> impl Iterator<Item = Part> {
        [self.less.then_some(Part::Less), self.more.then_some(Part::More), self.page].into_iter().flatten()
    }
}

/// 押してから最初の繰り返しまで (ナノ秒)。Windows 実機は 400 ミリ秒 (guest/scrollmsg.golden の hold)。
const FIRST: u64 = 400_000_000;
/// 繰り返しの間隔 (ナノ秒)。
const NEXT: u64 = 50_000_000;

/// 押した時刻 `now` の、最初の繰り返しの時刻。
#[must_use]
pub const fn first_repeat(now: Instant) -> Instant {
    Instant::from_nanos(now.nanos().saturating_add(FIRST))
}

/// 繰り返した時刻 `now` の、次の繰り返しの時刻。
#[must_use]
pub const fn next_repeat(now: Instant) -> Instant {
    Instant::from_nanos(now.nanos().saturating_add(NEXT))
}

/// SB_ENDSCROLL。
pub const END: u32 = 8;
/// SB_THUMBPOSITION。
pub const POSITION: u32 = 4;
/// SB_THUMBTRACK。
pub const TRACKING: u32 = 5;

/// 押した部分を知らせる SB_* (つまみは SB_THUMBTRACK)。
#[must_use]
pub const fn code(part: Part) -> u32 {
    match part {
        Part::Less => 0,
        Part::More => 1,
        Part::PageLess => 2,
        Part::PageMore => 3,
        Part::Thumb => TRACKING,
    }
}

/// WM_HSCROLL・WM_VSCROLL の wParam: 下の語が符号、上の語がつまみの位置 (SB_THUMBTRACK と SB_THUMBPOSITION だけ)。
#[must_use]
pub const fn word(code: u32, pos: i32) -> u32 {
    let low = code & 0xFFFF;
    if matches!(code, POSITION | TRACKING) { low | (pos.cast_unsigned() << 16) } else { low }
}
