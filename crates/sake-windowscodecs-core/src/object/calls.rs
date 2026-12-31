//! 全ての物の IUnknown。

use sake_save::Save;
use sake_winapi::portable::WordOut;
use sake_winapi::word::Word;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::guestly::pointed;
use crate::answering::{Stop, foreign, settled};
use crate::object::{Face, Object};
use crate::object::faces::answering;
use crate::refusal::Refusal;
use crate::source::Objects;

#[cfg(test)]
mod tests;

/// IUnknown の方法の借りる状態。
pub struct State<'a> {
    /// WIC の物の表。
    pub objects: &'a mut Objects,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだプログラムの番地の幅。ゲストの物の表を読むのに使う。
    pub word: Word,
}

impl State<'_> {
    /// 出力先へ `addr` を書き、`this` の参照を一つ増やして S_OK。
    fn handed(&mut self, this: u32, out: WordOut, addr: u32) -> Result<Step<NewFace, Shown>, Halt> {
        pointed(&mut self.guest, out, addr)?;
        self.objects.add_ref(this, foreign())?;
        Ok(Step::Done(Answer::new(0)))
    }
}

/// `this` の物の面 `face` のポインタを作る頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewFace {
    /// 物のポインタ。
    pub this: ComObject,
    /// 作る面。
    pub face: Face,
}

impl Ask for NewFace {
    type Reply = u32;
}

/// 新しい物を参照 1 で作る頼み。返るのはそのポインタ。
#[derive(Debug)]
pub struct NewWicObject(pub Object);

impl Ask for NewWicObject {
    type Reply = u32;
}

/// 面を作った後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shown {
    /// 尋ねられた物。
    this: u32,
    /// ポインタの出力先。
    out: WordOut,
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: WIC の物でないポインタは `NotWicObject` で止まる。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake_windowscodecs_core::object::calls::tests::references_count_up)
pub fn add_ref(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.objects.add_ref(this.0, foreign()).map(Answer::new)
}

/// IUnknown::QueryInterface。
pub struct QueryInterface;

impl Operation for QueryInterface {
    type Args = (ComObject, Va, WordOut);
    type State<'a> = State<'a>;
    type Ask = NewFace;
    type Next = Shown;

    /// # 契約
    /// - 拒む: WIC の物でないポインタと、測っていない IID は止まる。読めないか書けなければ access violation
    /// - 後: 出力先の NULL は E_INVALIDARG。答える IID なら面ごとに決まった一つのポインタを書き、参照を一つ増やして S_OK。答えない IID は NULL を書いて E_NOINTERFACE @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake_windowscodecs_core::object::calls::tests::a_known_face_is_handed_out_again)
    fn start(mut state: State<'_>, (this, iid, out): Self::Args) -> Result<Step<NewFace, Shown>, Halt> {
        if out.at().get() == 0 {
            return Ok(Step::Done(settled(Err(Stop::Refused(Refusal::InvalidArgument)))?));
        }
        let iid = state.guest.read::<16>(iid)?;
        let Some(face) = answering(state.objects, this.0, iid).map_err(|case| Halt::Refused(case.into()))? else {
            pointed(&mut state.guest, out, 0)?;
            return Ok(Step::Done(settled(Err(Stop::Refused(Refusal::NoInterface)))?));
        };
        match state.objects.face(this.0, face) {
            Some(addr) => state.handed(this.0, out, addr),
            None => Ok(Step::Ask(NewFace { this, face }, Shown { this: this.0, out })),
        }
    }

    fn resume(mut state: State<'_>, shown: Shown, address: u32) -> Result<Step<NewFace, Shown>, Halt> {
        state.handed(shown.this, shown.out, address)
    }
}
