//! 流れの状態だけで答える IWICStream の方法。

use sake_winapi::args::{ComObject, Flags, Offset};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::answering::{Stop, foreign, settled};
use crate::refusal::Refusal;

#[cfg(test)]
mod tests;

/// IWICStream の物を番地で引く。
pub trait Streams {
    /// 番地 `at` の IWICStream が初期化の後か。IWICStream でなければ `None`。
    fn initialized(&self, at: u32) -> Option<bool>;
}

/// IWICStream の方法の借りる状態。
pub struct State<'a> {
    /// IWICStream の物。
    pub streams: &'a dyn Streams,
}

impl State<'_> {
    /// `this` が初期化の後か。
    fn begun(&self, this: ComObject) -> Result<bool, Halt> {
        self.streams.initialized(this.0).ok_or_else(foreign)
    }

    /// Windows が作らなかった方法の答え。
    fn never(&self, this: ComObject) -> Result<Answer, Halt> {
        self.begun(this)?;
        settled(Err(Stop::Refused(Refusal::NotImplemented)))
    }
}

/// IWICStream::Commit。
///
/// # 契約
/// - 拒む: IWICStream でなければ `NotWicObject` で止まる
/// - 後: 初期化の前は WINCODEC_ERR_NOTINITIALIZED、後は旗によらず S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::calls::tests::only_commit_answers_by_the_state)
pub fn commit(state: State<'_>, (this, _flags): (ComObject, Flags)) -> Result<Answer, Halt> {
    let begun = state.begun(this)?;
    settled(if begun { Ok(()) } else { Err(Stop::Refused(Refusal::NotInitialized)) })
}

/// IWICStream::SetSize。
///
/// # 契約
/// - 拒む: IWICStream でなければ `NotWicObject` で止まる
/// - 後: E_NOTIMPL @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::calls::tests::only_commit_answers_by_the_state)
pub fn set_size(state: State<'_>, (this, ..): (ComObject, Offset, Offset)) -> Result<Answer, Halt> {
    state.never(this)
}

/// IWICStream::CopyTo。
///
/// # 契約
/// - 拒む: IWICStream でなければ `NotWicObject` で止まる
/// - 後: E_NOTIMPL @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::calls::tests::only_commit_answers_by_the_state)
pub fn copy_to(state: State<'_>, (this, ..): (ComObject, ComObject, Offset, Offset, Va, Va)) -> Result<Answer, Halt> {
    state.never(this)
}

/// IWICStream::Revert。
///
/// # 契約
/// - 拒む: IWICStream でなければ `NotWicObject` で止まる
/// - 後: E_NOTIMPL @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::calls::tests::only_commit_answers_by_the_state)
pub fn revert(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.never(this)
}

/// IWICStream::LockRegion と UnlockRegion。
///
/// # 契約
/// - 拒む: IWICStream でなければ `NotWicObject` で止まる
/// - 後: E_NOTIMPL @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::calls::tests::only_commit_answers_by_the_state)
pub fn lock_region(state: State<'_>, (this, ..): (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Answer, Halt> {
    state.never(this)
}

/// IWICStream::Clone。
///
/// # 契約
/// - 拒む: IWICStream でなければ `NotWicObject` で止まる
/// - 後: E_NOTIMPL @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::calls::tests::only_commit_answers_by_the_state)
pub fn clone_stream(state: State<'_>, (this, _out): (ComObject, Va)) -> Result<Answer, Halt> {
    state.never(this)
}
