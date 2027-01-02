//! システムのイメージ一覧。shell32 の SHGetFileInfoW が、comctl32 の一覧として作らせる。絵は sake の自前のもの
//! ([`crate::sysart`])。

use sake_ordered::BTreeMap;
use sake_core::end::Broken;
use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::strip::Grain;
use sake_gdi32_core::surface::Depth;
use sake_geom::{Point, Size};
use sake_save::Save;
use sake_winapi::args::DataLength;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::imagelist::ink::{Cel, Cmd, Edit, Request, Script, Told};
use crate::imagelist::making::strips;
use crate::imagelist::{List, Lists};
use crate::layout::frame;
use crate::pixels::CLR_NONE;
use crate::sysart::ALL;

#[cfg(test)]
mod tests;

/// 途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 帯を作って絵を描いた。
    Painted(u32),
    /// 並びを覚えた。
    Inserted(u32),
}

/// 一辺 `side` のシステムの一覧のハンドル。同じ大きさには同じハンドルを返す。
pub struct SystemList;

impl Operation for SystemList {
    type Args = (DataLength,);
    type State<'a> = Lists<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(state: Lists<'_>, (side,): Self::Args) -> Result<Step<Request, Next>, Halt> {
        let side = side.0;
        if let Some(&handle) = state.system.get(&side) {
            return Ok(Step::Done(Answer::new(handle)));
        }
        let size = [side, side];
        let mut script = Script::default();
        let made = strips(&mut script, Grain::Section(Depth::Rgb32), true, size, count()?);
        for (index, art) in (0..count()?).zip(ALL) {
            let (corner, extent) = frame(index, size);
            let cel = Cel { corner: Point { x: corner.0, y: corner.1 }, side: Size { width: extent.0.unsigned_abs(), height: extent.1.unsigned_abs() } };
            let area = [corner.0, corner.1, extent.0, extent.1];
            script.push(Cmd::Edit { bitmap: made.image, area, edit: Edit::Art(art, cel) });
            if let Some(mask) = made.mask {
                script.push(Cmd::Edit { bitmap: mask, area, edit: Edit::ArtMask(art, cel) });
            }
        }
        Ok(Step::Ask(script.run("SystemImageList"), Next::Painted(side)))
    }

    fn resume(state: Lists<'_>, rest: Next, told: Told) -> Result<Step<Request, Next>, Halt> {
        match (rest, told) {
            (Next::Painted(side), Told::Ran(ran)) => {
                let &[image, mask] = ran.as_slice() else { return Err(Halt::Broken(Broken::State("システムの一覧の帯"))) };
                Ok(Step::Ask(Request::Insert(listed(side, (image, mask))?), Next::Inserted(side)))
            }
            (Next::Inserted(side), Told::Handle(handle)) => {
                state.system.insert(side, handle);
                Ok(Step::Done(Answer::new(handle)))
            }
            _ => Err(Halt::Broken(Broken::State("システムの一覧の続きと答え"))),
        }
    }
}

/// 絵の数。
fn count() -> Result<u32, Halt> {
    u32::try_from(ALL.len()).map_err(|_| Halt::Broken(Broken::State("システムの絵の数")))
}

/// 一辺 `side` の、全ての絵の入った並び。
fn listed(side: u32, (image, mask): (Hgdi, Hgdi)) -> Result<List, Halt> {
    let count = count()?;
    Ok(List { flags: None, size: [side, side], count, capacity: count, grow: 1, grain: Grain::Section(Depth::Rgb32), background: CLR_NONE, image, mask: Some(mask), untouched: false, overlays: BTreeMap::new(), blend: None })
}
