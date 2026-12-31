//! `EnumObjects`: DC の種類と色の深さによらず、同じ決まったペンとブラシを順に呼び戻しへ渡す。
//!
//! ペンは五つの線の種類 (PS_SOLID から PS_DASHDOTDOT) ごとに 20 色。ブラシは 20 色の単色の後、六つの網掛けごとに 20 色。
//! 呼び戻しが 0 を返せば止めて 0、全部渡せば最後の呼び戻しの答え。

use sake_save::Save;
use sake_winapi::args::{Hdc, Number, Param};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Callout, Passed};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::typeface::enumerating::Listing;

/// 渡す色 (COLORREF)。渡す順。
const COLORS: [u32; 20] = [
    0x0000_0000, 0x00FF_FFFF, 0x0000_00FF, 0x0000_FF00, 0x0000_FFFF, 0x00FF_0000, 0x00FF_00FF, 0x00FF_FF00, 0x0080_8080, 0x00C0_C0C0,
    0x0000_0080, 0x0000_8000, 0x0000_8080, 0x0080_0000, 0x0080_0080, 0x0080_8000, 0x00C0_DCC0, 0x00F0_C8A4, 0x00F0_FBFF, 0x00A4_A0A0,
];
/// 単色のブラシの種類 BS_SOLID。
const BS_SOLID: u32 = 0;
/// 網掛けのブラシの種類 BS_HATCHED。
const BS_HATCHED: u32 = 2;
/// ペンの線の種類の数。
const PEN_STYLES: u32 = 5;
/// 網掛けの種類の数。
const HATCHES: u32 = 6;

/// 列挙する物の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// `OBJ_PEN`。
    Pen,
    /// `OBJ_BRUSH`。
    Brush,
}

impl Kind {
    /// `nObjectType` の種類。ペンとブラシの他は無い。
    #[must_use]
    pub const fn of(raw: u32) -> Option<Self> {
        match raw {
            1 => Some(Self::Pen),
            2 => Some(Self::Brush),
            _ => None,
        }
    }
}

/// `index` 番目の LOGPEN か LOGBRUSH のバイト。全部渡した後は無い。
#[must_use]
pub fn record(kind: Kind, index: u32) -> Option<Vec<u8>> {
    let colors = u32::try_from(COLORS.len()).ok()?;
    let color = *COLORS.get(usize::try_from(index.checked_rem(colors)?).ok()?)?;
    let group = index.checked_div(colors)?;
    let words: &[u32] = match kind {
        Kind::Pen if group < PEN_STYLES => &[group, 0, 0, color],
        Kind::Brush if group == 0 => &[BS_SOLID, color, 0],
        Kind::Brush if group <= HATCHES => &[BS_HATCHED, color, group.checked_sub(1)?],
        Kind::Pen | Kind::Brush => return None,
    };
    Some(words.iter().flat_map(|word| word.to_le_bytes()).collect())
}

/// 途中の `EnumObjects`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Listed {
    target: u32,
    data: u32,
    kind: Kind,
    index: u32,
}

/// 次の物の呼び戻し、無ければ `last` で終わる。
fn advance(mut listed: Listed, last: u32) -> Step<Callout, Listed> {
    let Some(object) = record(listed.kind, listed.index) else { return Step::Done(Answer::new(last)) };
    listed.index = listed.index.saturating_add(1);
    Step::Ask(Callout { target: listed.target, passed: Passed::Object(object), data: u64::from(listed.data) }, listed)
}

/// `EnumObjects(DC, 種類, 呼び戻し, lParam)`。ペンとブラシの他の種類は ERROR_INVALID_PARAMETER で 0。DC でないハンドルは
/// 最後のエラーを変えずに 0。拒むもの: NULL の呼び戻し (測っていない)。
pub struct EnumObjects;

impl Operation for EnumObjects {
    type Args = (Hdc, Number, Va, Param);
    type State<'a> = &'a dyn Listing;
    type Ask = Callout;
    type Next = Listed;

    fn start(table: &dyn Listing, (dc, kind, target, data): Self::Args) -> Result<Step<Callout, Listed>, Halt> {
        let Some(kind) = Kind::of(kind.0) else { return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0))) };
        if !table.is_dc(Hgdi(dc.0)) {
            return Ok(Step::Done(Answer::new(0)));
        }
        if target.get() == 0 {
            return Err(Halt::Refused(Gdi32Case::EnumerationWithoutCallback.into()));
        }
        Ok(advance(Listed { target: target.get(), data: data.0, kind, index: 0 }, 0))
    }

    fn resume(_: &dyn Listing, listed: Listed, result: u32) -> Result<Step<Callout, Listed>, Halt> {
        Ok(if result == 0 { Step::Done(Answer::new(0)) } else { advance(listed, result) })
    }
}

#[cfg(test)]
mod tests;
