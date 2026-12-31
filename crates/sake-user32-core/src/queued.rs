//! 呼んだスレッドのメッセージの列を、無ければ作ってから使う関数 (`PostQuitMessage`・`SetMessageExtraInfo`・`SetKeyboardState`・
//! `GetInputState`)。列を作ることと、待っている取り出しを起こすことは頼み ([`QueueAsk`]) にする。

#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use kome::{Instant, ObjectId, ThreadId};
use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use crate::changes::{QS_KEY, QS_MOUSEBUTTON};
use crate::keyboard::calls::read_state;
use crate::keys::Keys;
use crate::queue::{Queue, Queues};

/// 列の関数の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueAsk {
    /// スレッドの列を、無ければ作る。
    Open(ThreadId),
    /// 列の合図を立てて、待っている取り出しを起こす。
    Wake(ThreadId, ObjectId),
    /// 期限の来た、まだ積んでいないマウスの動きを積む。
    Overdue,
}

impl Ask for QueueAsk {
    type Reply = ();
}

/// 列の関数の借りる状態。
pub struct Queuing<'a, S> {
    /// スレッドごとの列。
    pub queues: &'a mut Queues<S>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 今の時刻。
    pub now: Instant,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

impl<S> Queuing<'_, S> {
    /// 呼んだスレッドの列。[`QueueAsk::Open`] の後にだけ呼ぶ。
    fn queue(&mut self) -> Result<&mut Queue<S>, Halt> {
        self.queues.get_mut(&self.thread).ok_or(Halt::Broken(Broken::State("メッセージの列が無い")))
    }
}

/// `PostQuitMessage` の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Quitting {
    /// 列ができたら、終了コードの印を立てる。
    Opened(u32),
    /// 起こしたら終わる。
    Woken,
}

/// `PostQuitMessage`。
///
/// # 契約
/// - 後: 呼んだスレッドの列に終了コードの印を立て、起こして 0 @test(a_quit_is_marked_and_wakes) @test(sake::guests queuestat::the_default_host_matches_windows)
pub struct PostQuitMessage<S>(PhantomData<S>);

impl<S: 'static> Operation for PostQuitMessage<S> {
    type Args = (Number,);
    type State<'a> = Queuing<'a, S>;
    type Ask = QueueAsk;
    type Next = Quitting;

    fn start(state: Queuing<'_, S>, (code,): (Number,)) -> Result<Step<QueueAsk, Quitting>, Halt> {
        Ok(Step::Ask(QueueAsk::Open(state.thread), Quitting::Opened(code.0)))
    }

    fn resume(mut state: Queuing<'_, S>, next: Quitting, (): ()) -> Result<Step<QueueAsk, Quitting>, Halt> {
        match next {
            Quitting::Opened(code) => {
                let thread = state.thread;
                let queue = state.queue()?;
                queue.post_quit(code);
                Ok(Step::Ask(QueueAsk::Wake(thread, queue.wake), Quitting::Woken))
            }
            Quitting::Woken => Ok(Step::Done(Answer::new(0))),
        }
    }
}

/// `SetMessageExtraInfo`。
///
/// # 契約
/// - 後: 呼んだスレッドの列の追加の語を引数にして、前の値を返す @test(extra_information_returns_the_previous_value) @test(sake::guests msgstate::the_default_host_matches_windows)
pub struct SetMessageExtraInfo<S>(PhantomData<S>);

impl<S: 'static> Operation for SetMessageExtraInfo<S> {
    type Args = (Number,);
    type State<'a> = Queuing<'a, S>;
    type Ask = QueueAsk;
    type Next = u32;

    fn start(state: Queuing<'_, S>, (value,): (Number,)) -> Result<Step<QueueAsk, u32>, Halt> {
        Ok(Step::Ask(QueueAsk::Open(state.thread), value.0))
    }

    fn resume(mut state: Queuing<'_, S>, value: u32, (): ()) -> Result<Step<QueueAsk, u32>, Halt> {
        Ok(Step::Done(Answer::new(state.queue()?.last.put_extra(value))))
    }
}

/// `SetKeyboardState`。
///
/// # 契約
/// - 拒む: 読めない配列
/// - 後: 呼んだスレッドの列の同期のキーの状態を、配列の 0x80 と 0x01 のビットにして TRUE @test(the_keyboard_state_keeps_the_two_bits) @test(sake::guests kbstate::the_default_host_matches_windows)
pub struct SetKeyboardState<S>(PhantomData<S>);

impl<S: 'static> Operation for SetKeyboardState<S> {
    type Args = (Va,);
    type State<'a> = Queuing<'a, S>;
    type Ask = QueueAsk;
    type Next = Vec<u8>;

    fn start(mut state: Queuing<'_, S>, (keys,): (Va,)) -> Result<Step<QueueAsk, Vec<u8>>, Halt> {
        let bytes = read_state(&mut state.guest, keys)?.to_vec();
        Ok(Step::Ask(QueueAsk::Open(state.thread), bytes))
    }

    fn resume(mut state: Queuing<'_, S>, bytes: Vec<u8>, (): ()) -> Result<Step<QueueAsk, Vec<u8>>, Halt> {
        let bytes = <[u8; 256]>::try_from(bytes).map_err(|_| Halt::Broken(Broken::State("キーの状態の長さ")))?;
        state.queue()?.keys = Keys::set_from(bytes);
        Ok(Step::Done(Answer::new(TRUE)))
    }
}

/// `GetInputState`。
///
/// # 契約
/// - 後: キーかボタンの入力が列にあれば TRUE。尋ねたことを列に記す @test(input_is_reported_from_the_queue) @test(sake::guests inputstate::the_default_host_matches_windows)
pub struct GetInputState<S>(PhantomData<S>);

impl<S: 'static> Operation for GetInputState<S> {
    type Args = ();
    type State<'a> = Queuing<'a, S>;
    type Ask = QueueAsk;
    type Next = ();

    fn start(state: Queuing<'_, S>, (): ()) -> Result<Step<QueueAsk, ()>, Halt> {
        Ok(Step::Ask(QueueAsk::Open(state.thread), ()))
    }

    fn resume(mut state: Queuing<'_, S>, (): (), (): ()) -> Result<Step<QueueAsk, ()>, Halt> {
        let now = state.now;
        let queue = state.queue()?;
        let found = queue.changes().pending(QS_KEY | QS_MOUSEBUTTON) != 0;
        queue.asked(QS_KEY | QS_MOUSEBUTTON, now);
        Ok(Step::Done(Answer::new(if found { TRUE } else { FALSE })))
    }
}
