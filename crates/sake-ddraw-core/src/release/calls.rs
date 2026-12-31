//! Release: 参照を一つ減らし、残りの数を返す。どの版の参照も尽きれば壊し、表示モードを替えていた本体なら画面の大きさを戻す。

#[cfg(test)]
mod tests;

use sake_winapi::args::ComObject;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::cover::calls::{Covering, Initial, Screenwise, Told};
use crate::cover::{Change, HOME_BITS, moves};
use crate::objects::Kind;

/// どのインターフェイスの Release も行う。
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = Surfaces<'a>;
    type Ask = Screenwise;
    type Next = Covering;

    fn start(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Step<Screenwise, Covering>, Halt> {
        let object = state.table.objects.get(&this.0).ok_or(Halt::Refused(DdrawCase::NotDirectDrawObject.into()))?;
        // ほかの版の参照で生きている面の、参照の尽きた版の Release は 0 を返すだけ (guest/d3d6part.golden の swaps の終わり)。
        if object.refs == 0 && matches!(object.kind, Kind::SurfaceFace { .. }) {
            return Ok(Step::Done(Answer::new(0)));
        }
        // 表示モードを替えた本体が消えれば、画面の大きさを戻して知らせる (ウィンドウはそのまま。guest/ddwindow.golden の release)。
        let core = state.table.core_of(state.table.counted(this.0));
        let before = match state.table.objects.get(&core).map(|object| &object.kind) {
            Some(Kind::Device(device)) => device.display.before,
            _other => None,
        };
        let mut freed = Vec::new();
        let left = state.table.release(this, 1, &mut freed)?;
        let restored = before.filter(|_| !state.table.objects.contains_key(&core));
        // 実機: 画面を戻す Release は、知らせを送る前に最後のエラーを 0 にする (guest/ddwindow.golden の release)。
        let initial = if restored.is_some() { Initial::Clear } else { Initial::Keep };
        let rest = restored.into_iter().flat_map(|screen| moves(Change::Mode { exclusive: false, screen, bits: HOME_BITS })).collect();
        Ok(Covering::new(None, rest, left, initial).begin(freed, |covering| covering))
    }

    fn resume(_: Surfaces<'_>, covering: Covering, told: Told) -> Result<Step<Screenwise, Covering>, Halt> {
        covering.resumed(told, |covering| covering)
    }
}
