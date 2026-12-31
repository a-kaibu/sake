//! IUnknown::Release。参照を減らして物を消すのは殻で、消えた物が持っていたゲストのオブジェクトの Release はここで順に呼ぶ。

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::word::Word;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::guestly::method;

#[cfg(test)]
mod tests;

/// IUnknown の表の Release の位置。
const RELEASE: u32 = 2;

/// Release の殻への頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 物の参照を一つ減らし、最後なら物を消す。
    Drop {
        /// 物。
        this: u32,
    },
    /// ゲストの関数を呼ぶ。
    Call(Invoke),
}

/// [`Wanted`] の済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Supplied {
    /// 減らした後の数と、消える前の物が持っていたゲストの作った源と、消えた物が持っていたゲームの流れ。
    Dropped {
        /// 残りの参照の数。
        left: u32,
        /// 物の持っていたゲストの作った源 (持つ数だけ並ぶ)。物が残れば呼ばない。
        held: Vec<u32>,
        /// 消えたデコーダーの持っていたゲームの流れ。
        streams: Vec<u32>,
    },
    /// ゲストの関数の戻り。
    Returned(Returned),
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// 参照を減らした。
    Dropping,
    /// Release を呼んだ。
    Releasing {
        /// これから呼ぶ物 (後ろから)。
        rest: Vec<u32>,
        /// 答える数。
        left: u32,
    },
}

/// Release の借りる状態。
pub struct State<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだプログラムの番地の幅。ゲストの物の表を読むのに使う。
    pub word: Word,
}

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

/// 次の物の Release を頼む。無ければ数を答える。
fn releasing(mut state: State<'_>, mut rest: Vec<u32>, left: u32) -> Stepped {
    let Some(object) = rest.pop() else { return Ok(Step::Done(Answer::new(left))) };
    let call = method(&mut state.guest, (object, state.word), RELEASE, vec![Argument::Value(object)])?;
    Ok(Step::Ask(Wanted::Call(call), Next::Releasing { rest, left }))
}

/// IUnknown::Release。
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 後: 参照を減らすことを頼む @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake_windowscodecs_core::object::releasing::tests::held_objects_are_released_once_the_object_is_gone)
    fn start(_: State<'_>, (this,): Self::Args) -> Stepped {
        Ok(Step::Ask(Wanted::Drop { this: this.0 }, Next::Dropping))
    }

    /// # 契約
    /// - 拒む: ゲストのオブジェクトの表を読めなければ access violation
    /// - 後: 0 なら持っていた源、続いて消えた物の流れの Release を順に呼び、減らした後の数を答える @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicincoming::the_default_host_matches_windows) @test(sake_windowscodecs_core::object::releasing::tests::held_objects_are_released_once_the_object_is_gone)
    fn resume(state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Dropping, Supplied::Dropped { left, held, streams }) => {
                let mut rest = if left == 0 { held } else { Vec::new() };
                rest.extend(streams);
                rest.reverse();
                releasing(state, rest, left)
            }
            (Next::Releasing { rest, left }, Supplied::Returned(_)) => releasing(state, rest, left),
            _ => Err(Halt::Broken(Broken::State("Release の頼みと違う答えが届いた"))),
        }
    }
}
