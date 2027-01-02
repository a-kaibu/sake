//! DrawFrameControl: 種類と状態を読み、矩形を読み、塗りを頼み、DFCS_ADJUSTRECT なら内側の矩形を書く。

use sake_core::end::Case;
use sake_save::Save;
use sake_winapi::args::{Flags, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{Asked, Stamp, frame, read};
use crate::cases::User32Case;
use crate::edge::{Drawing, read_sides, write_sides};

/// DC `dc` に `fills`、`checker`、`glyphs` の順で描く頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// DC。
    pub dc: u32,
    /// 論理の座標の矩形 (左・上・右・下) と色の番号。
    pub fills: Vec<([i32; 4], u8)>,
    /// 市松にする矩形。
    pub checker: Option<[i32; 4]>,
    /// 矢印の三角の矩形と色の番号。
    pub glyphs: Vec<([i32; 4], u8)>,
    /// 白の地に黒で置く印。
    pub stamp: Option<Stamp>,
}

impl Ask for Picture {
    type Reply = ();
}

/// 描いた後に残ること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Rest {
    /// 返す値が TRUE か。
    pub done: bool,
    /// LastError を 0 にするか (描けた矢印)。
    pub clears: bool,
    /// 矩形を書く番地 (DFCS_ADJUSTRECT のとき)。
    pub adjust: Option<u32>,
    /// 書く矩形。
    pub rect: [i32; 4],
}

/// `DrawFrameControl(DC, 矩形, 種類, 状態)`。測っていない種類と状態と、大きすぎる矢印とつまみは扱わない。
pub struct DrawFrameControl;

impl Operation for DrawFrameControl {
    type Args = (Hdc, Va, Flags, Flags);
    type State<'a> = Drawing<'a>;
    type Ask = Picture;
    type Next = Rest;

    fn start(mut view: Drawing<'_>, (dc, at, kind, state): Self::Args) -> Result<Step<Picture, Rest>, Halt> {
        let refused = || Halt::Refused(Case::from(User32Case::FrameControlState));
        let control = read(Asked { kind: kind.0, state: state.0 }).ok_or_else(refused)?;
        let sides = read_sides(&mut view.guest, at)?;
        let drawn = frame(control, sides).ok_or_else(refused)?;
        let adjust = control.adjusts().then_some(at.get());
        let rest = Rest { done: drawn.done, clears: (drawn.done && control.clears_error()) || control.clears_anyway(sides), adjust, rect: drawn.rect };
        Ok(Step::Ask(Picture { dc: dc.0, fills: drawn.fills, checker: drawn.checker, glyphs: drawn.glyphs, stamp: drawn.stamp }, rest))
    }

    fn resume(mut view: Drawing<'_>, rest: Rest, (): ()) -> Result<Step<Picture, Rest>, Halt> {
        if let Some(at) = rest.adjust {
            write_sides(&mut view.guest, Va::new(at), rest.rect)?;
        }
        let value = if rest.done { TRUE } else { FALSE };
        let answer = if rest.clears { Answer::fail(WinError::SUCCESS, value) } else { Answer::new(value) };
        Ok(Step::Done(answer))
    }
}
