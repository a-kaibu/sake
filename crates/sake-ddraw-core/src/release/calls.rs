//! Release: 参照を一つ減らし、残りの数を返す。どの版の参照も尽きれば壊し、表示モードを替えていた本体なら画面の大きさを戻す。

#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::cover::{Change, HOME_BITS, Move, Shift, moves};
use crate::objects::Kind;
use crate::unlink::Cleanup;

/// Release が順に頼むもの。
#[derive(Debug, PartialEq, Eq)]
pub enum Releasing {
    /// 表から外したものを返す。
    Free(Cleanup),
    /// 画面の大きさを戻す手。
    Shift {
        /// 手。
        shift: Shift,
        /// 手の前に最後のエラーを 0 にするか。
        clears: bool,
    },
}

impl Ask for Releasing {
    type Reply = ();
}

/// 頼みを待つ間に持つもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Released {
    /// 残りの手。
    rest: Vec<Move>,
    /// 残りの参照の数。
    left: u32,
    /// 画面の大きさを戻すか。
    restores: bool,
    /// まだ手を一つも頼んでいないか。
    first: bool,
}

/// 残りの手を一つ頼む。無ければ答える。
fn advance(mut released: Released) -> Step<Releasing, Released> {
    if released.rest.is_empty() {
        // 実機: 切り替えた呼び出しの後の最後のエラーは 0 (guest/ddwindow.golden)。
        let answer = if released.restores { Answer::fail(WinError::SUCCESS, released.left) } else { Answer::new(released.left) };
        return Step::Done(answer);
    }
    let step = released.rest.remove(0);
    // 実機: 画面を戻す Release は、知らせを送る前に最後のエラーを 0 にする (guest/ddwindow.golden の release)。
    let clears = released.first;
    released.first = false;
    Step::Ask(Releasing::Shift { shift: Shift { window: None, step }, clears }, released)
}

/// どのインターフェイスの Release も行う。
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = Surfaces<'a>;
    type Ask = Releasing;
    type Next = Released;

    fn start(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Step<Releasing, Released>, Halt> {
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
        let restores = restored.is_some();
        let rest = restored.into_iter().flat_map(|screen| moves(Change::Mode { exclusive: false, screen, bits: HOME_BITS })).collect();
        let released = Released { rest, left, restores, first: true };
        Ok(if freed.is_empty() { advance(released) } else { Step::Ask(Releasing::Free(Cleanup(freed)), released) })
    }

    fn resume(_: Surfaces<'_>, released: Released, (): ()) -> Result<Step<Releasing, Released>, Halt> {
        Ok(advance(released))
    }
}
