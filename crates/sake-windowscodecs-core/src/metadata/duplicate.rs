//! IEnumString::Clone。物の区画を作るのは殻で、[`CopyListing`] で頼む。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::answering::{Stop, foreign, settled};
use crate::refusal::Refusal;

#[cfg(test)]
mod tests;

/// 列挙 `of` と同じ位置の参照 1 の列挙を作り、そのポインタを返す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyListing {
    /// 写す列挙。
    pub of: u32,
}

impl Ask for CopyListing {
    type Reply = u32;
}

/// 列挙を作った後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Copied {
    /// ポインタの出力先。
    out: Va,
}

/// 列挙の物を番地で引く。
pub trait Enumerations {
    /// 番地 `at` が列挙か。
    fn is_listing(&self, at: u32) -> bool;
}

/// Clone の借りる状態。
pub struct State<'a> {
    /// 列挙の物。
    pub listings: &'a dyn Enumerations,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// IEnumString::Clone。
pub struct CloneListing;

impl Operation for CloneListing {
    type Args = (ComObject, Va);
    type State<'a> = State<'a>;
    type Ask = CopyListing;
    type Next = Copied;

    fn start(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Step<CopyListing, Copied>, Halt> {
        if !state.listings.is_listing(this.0) {
            return Err(foreign());
        }
        if out.get() == 0 {
            return Ok(Step::Done(settled(Err(Stop::Refused(Refusal::InvalidArgument)))?));
        }
        Ok(Step::Ask(CopyListing { of: this.0 }, Copied { out }))
    }

    fn resume(mut state: State<'_>, copied: Copied, address: u32) -> Result<Step<CopyListing, Copied>, Halt> {
        state.guest.write(copied.out, &address.to_le_bytes())?;
        Ok(Step::Done(Answer::new(0)))
    }
}
