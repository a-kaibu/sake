//! DrawEdge: 矩形を読み、縁の塗りを頼み、BF_ADJUST なら残りの矩形を書く。

use sake_core::end::Case;
use sake_save::Save;
use sake_winapi::args::{Flags, Hdc};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{ADJUST, BOTTOM, FLAT, LEFT, MIDDLE, MONO, RIGHT, SOFT, TOP, edge};
use crate::cases::User32Case;
use crate::masks::Mask;

/// DC `dc` に `fills` を順に塗る頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fills {
    /// DC。
    pub dc: u32,
    /// 論理の座標の矩形 (左・上・右・下) と色の番号。
    pub fills: Vec<([i32; 4], u8)>,
}

impl Ask for Fills {
    type Reply = ();
}

/// 塗った後に残ること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Rest {
    /// 返す値が TRUE か。
    pub done: bool,
    /// 矩形を書く番地と中身 (BF_ADJUST のとき)。
    pub adjust: Option<u32>,
    /// 書く矩形。
    pub rect: [i32; 4],
}

/// DrawEdge の借りる状態。
pub struct Drawing<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `DrawEdge(DC, 矩形, 縁の形, 旗)`。16 以上の縁の形、対角線などの測っていない旗、二つ以上の塗り方は扱わない。
pub struct DrawEdge;

impl Operation for DrawEdge {
    type Args = (Hdc, Va, Flags, Flags);
    type State<'a> = Drawing<'a>;
    type Ask = Fills;
    type Next = Rest;

    fn start(mut view: Drawing<'_>, (dc, at, shape, flags): Self::Args) -> Result<Step<Fills, Rest>, Halt> {
        let refused = || Halt::Refused(Case::from(User32Case::DrawEdgeFlags));
        let shape = u8::try_from(shape.0).ok().filter(|shape| *shape < 16).ok_or_else(refused)?;
        let styles = Mask(SOFT | FLAT | MONO).kept(flags.0);
        if flags.0 & !(LEFT | TOP | RIGHT | BOTTOM | MIDDLE | SOFT | ADJUST | FLAT | MONO) != 0 || styles.count_ones() > 1 {
            return Err(refused());
        }
        let bytes: [u8; 16] = view.guest.read(at)?;
        let mut rect = [0_i32; 4];
        for (side, bytes) in rect.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *side = i32::from_le_bytes(*bytes);
        }
        let done = edge(rect, shape, flags.0);
        let adjust = (flags.0 & ADJUST != 0).then_some(at.get());
        Ok(Step::Ask(Fills { dc: dc.0, fills: done.fills }, Rest { done: done.done, adjust, rect: done.rect }))
    }

    fn resume(mut view: Drawing<'_>, rest: Rest, (): ()) -> Result<Step<Fills, Rest>, Halt> {
        if let Some(at) = rest.adjust {
            let bytes: Vec<u8> = rest.rect.iter().flat_map(|side| side.to_le_bytes()).collect();
            view.guest.write(Va::new(at), &bytes)?;
        }
        Ok(Step::Done(Answer::new(if rest.done { TRUE } else { FALSE })))
    }
}
