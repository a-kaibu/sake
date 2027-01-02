//! IWICStream を、ほかの流れかファイルの上に初期化する方法。参照を足すのとファイルを開くのは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicstream.golden) で測った。初期化は一度だけで、断られた初期化は数えない。

use sake_core::end::Broken;
use sake_num::Halves;
use sake_ole32_core::flow::Spot;
use sake_save::Save;
use sake_winapi::args::{AccessMask, ComObject, DataLength, Offset};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::Flow;
use super::calls::{Flows, flow_of};
use crate::answering::{Stop, given, settled};
use crate::refusal::Refusal;

#[cfg(test)]
mod tests;

/// 流れの初期化の殻への頼み。`this` は IWICStream の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 流れ `under` の見える参照を一つ足し、`this` の中の流れを `flow` にする。
    Lay {
        /// 流れ。
        this: u32,
        /// 下の流れ。
        under: u32,
        /// 中の流れ。
        flow: Flow,
    },
    /// 名前のファイルを開き、読み終えた答えでそのまま呼び出しを終える。
    Open {
        /// 流れ。
        this: u32,
        /// UTF-16 の名前。
        name: Va,
        /// 求めるアクセス。
        access: u32,
    },
}

/// [`Wanted::Lay`] が済んだこと。[`Wanted::Open`] は殻がそのまま答える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Laid;

impl Ask for Wanted {
    type Reply = Laid;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Next {
    /// S_OK を答える。
    Done,
    /// 殻が答えるので、続きは来ない。
    Opening,
}

/// 流れの初期化の借りる状態。
pub struct State<'a> {
    /// 中の流れ。
    pub flows: &'a dyn Flows,
}

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

fn refused(refusal: Refusal) -> Stepped {
    Ok(Step::Done(settled(Err(Stop::Refused(refusal)))?))
}

/// 初期化の前の流れであること。
const fn unset(flow: Flow) -> Result<(), Refusal> {
    match flow {
        Flow::New => Ok(()),
        Flow::Memory { .. } | Flow::Over(_) | Flow::Region { .. } | Flow::File(_) | Flow::Out(_) => Err(Refusal::WrongState),
    }
}

/// 頼みが済んだ後は S_OK。
const fn finished(next: Next) -> Stepped {
    match next {
        Next::Done => Ok(Step::Done(Answer::new(0))),
        Next::Opening => Err(Halt::Broken(Broken::State("ファイルを開く頼みに答えが届いた"))),
    }
}

/// IWICStream::InitializeFromIStream。
pub struct InitializeFromIStream;

impl Operation for InitializeFromIStream {
    type Args = (ComObject, ComObject);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: IWICStream でない物は `NotWicObject` で止まる
    /// - 後: 二度目は WINCODEC_ERR_WRONGSTATE、流れの NULL は E_INVALIDARG。他は位置を分け合う流れにする @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::laying::tests::a_stream_is_laid_once) @kani(wic_refusals_are_failures)
    fn start(state: State<'_>, (this, under): Self::Args) -> Stepped {
        let flow = flow_of(state.flows, this)?;
        if let Err(refusal) = unset(flow).and_then(|()| given(under.0)) {
            return refused(refusal);
        }
        Ok(Step::Ask(Wanted::Lay { this: this.0, under: under.0, flow: Flow::Over(under.0) }, Next::Done))
    }

    /// # 契約
    /// - 後: S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::laying::tests::a_stream_is_laid_once)
    fn resume(_: State<'_>, next: Next, Laid: Laid) -> Stepped {
        finished(next)
    }
}

/// IWICStream::InitializeFromIStreamRegion。
pub struct InitializeFromIStreamRegion;

impl Operation for InitializeFromIStreamRegion {
    type Args = (ComObject, ComObject, Offset, Offset, DataLength, Offset);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: IWICStream でない物は `NotWicObject` で止まる
    /// - 後: 流れの NULL は ERROR_INVALID_HANDLE の HRESULT、二度目は WINCODEC_ERR_WRONGSTATE。他は `start` からの `size` バイト (64 ビット) の、自分の位置を持つ流れにする。元の流れに在るかは見ない @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::laying::tests::a_region_keeps_its_own_place)
    fn start(state: State<'_>, (this, under, start, start_high, size, size_high): Self::Args) -> Stepped {
        let flow = flow_of(state.flows, this)?;
        if under.0 == 0 {
            return refused(Refusal::InvalidHandle);
        }
        if let Err(refusal) = unset(flow) {
            return refused(refusal);
        }
        let start = Halves { low: start.0, high: start_high.0 }.whole();
        let size = Halves { low: size.0, high: size_high.0 }.whole();
        let flow = Flow::Region { under: under.0, start, size, at: Spot::At(0) };
        Ok(Step::Ask(Wanted::Lay { this: this.0, under: under.0, flow }, Next::Done))
    }

    /// # 契約
    /// - 後: S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::laying::tests::a_region_keeps_its_own_place)
    fn resume(_: State<'_>, next: Next, Laid: Laid) -> Stepped {
        finished(next)
    }
}

/// IWICStream::InitializeFromFilename。
pub struct InitializeFromFilename;

impl Operation for InitializeFromFilename {
    type Args = (ComObject, Va, AccessMask);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: IWICStream でない物は `NotWicObject` で止まる
    /// - 後: 名前の NULL は E_INVALIDARG、二度目は WINCODEC_ERR_WRONGSTATE。他はファイルを開く @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::laying::tests::a_file_is_opened_only_by_a_named_new_stream) @kani(wic_refusals_are_failures)
    fn start(state: State<'_>, (this, name, access): Self::Args) -> Stepped {
        let flow = flow_of(state.flows, this)?;
        if let Err(refusal) = given(name.get()).and_then(|()| unset(flow)) {
            return refused(refusal);
        }
        Ok(Step::Ask(Wanted::Open { this: this.0, name, access: access.0 }, Next::Opening))
    }

    /// # 契約
    /// - 拒む: 開く頼みの答えは届かない
    /// - 後: 進まない @test(sake_windowscodecs_core::stream::laying::tests::a_file_is_opened_only_by_a_named_new_stream)
    fn resume(_: State<'_>, next: Next, Laid: Laid) -> Stepped {
        finished(next)
    }
}
