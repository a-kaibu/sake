//! `PostMessageA`・`PostMessageW`・`PostThreadMessageA`・`PostThreadMessageW`。投函できる番号と積む wParam は [`rules`]。
//! 相手の列を作ることと起こすことは頼み ([`QueueAsk`]) にする。

#[cfg(kani)]
mod proofs;
pub mod rules;
#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use kome::{Instant, ThreadId};
use sake_core::end::{Broken, Case};
use sake_geom::Point;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::encoding::Encoding;
use sake_kernel32_core::handles::ThreadIds;
use sake_save::Save;
use sake_winapi::args::{Hwnd, MessageNumber, ThreadNumber};
use sake_winapi::error::WinError;
use sake_winapi::portable::{MessageLparam, MessageWparam};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::message::{Msg, TickCount};
use crate::posted::{Posted, point};
use crate::queue::Queues;
use crate::queued::QueueAsk;
use crate::stray::{Strays, missing};
use crate::threadinfo::with_queue;
use crate::windows::Windows;
use rules::{LAST_MESSAGE, PostTo, Posting, Words, posting};

/// 投函の関数の借りる状態。
pub struct Postal<'a, S> {
    /// スレッドごとの列。
    pub queues: &'a mut Queues<S>,
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// スレッドの番号。
    pub ids: &'a dyn ThreadIds,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// ゲストの文字の設定。
    pub code_page: CodePage,
    /// 今の時刻。
    pub now: Instant,
    /// カーソルの位置。
    pub cursor: Point<i32>,
}

/// 投函の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Sending {
    /// 相手の列ができたら積む。
    Opened {
        /// 相手のスレッド。
        owner: ThreadId,
        /// 積むメッセージ。
        message: Msg,
    },
    /// 起こしたら終わる。
    Woken,
}

/// 投函の一手。
type Turn = Result<Step<QueueAsk, Sending>, Halt>;

const fn done(answer: Answer) -> Turn {
    Ok(Step::Done(answer))
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

impl<S> Postal<'_, S> {
    /// `owner` の列へ、`hwnd` 宛ての番号 `message` と二つの引数を積む一手。
    fn send(&self, owner: ThreadId, hwnd: Hwnd, message: u32, (wparam, lparam): (u64, u64)) -> Turn {
        let time = TickCount::at(self.now);
        let pt = point(Posted { message, lparam }, self.cursor);
        Ok(Step::Ask(QueueAsk::Open(owner), Sending::Opened { owner, message: Msg { hwnd: hwnd.0, message, wparam, lparam, time, pt } }))
    }

    fn resumed(&mut self, next: Sending) -> Turn {
        match next {
            Sending::Opened { owner, message } => {
                let queue = self.queues.get_mut(&owner).ok_or(Halt::Broken(Broken::State("メッセージの列が無い")))?;
                queue.post(message);
                Ok(Step::Ask(QueueAsk::Wake(owner, queue.wake), Sending::Woken))
            }
            Sending::Woken => done(Answer::new(TRUE)),
        }
    }

    fn post(&self, encoding: Encoding, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, MessageWparam, MessageLparam)) -> Turn {
        if hwnd.0 == HWND_BROADCAST {
            return Err(refused(User32Case::Broadcast));
        }
        // 番号の範囲はウィンドウより先に、番号ごとの投函の可否は後に見る (guest/postsys.golden の gone)。
        if message.0 > LAST_MESSAGE {
            return done(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
        }
        let owner = if hwnd.0 == 0 {
            self.thread
        } else {
            match self.windows.get(&hwnd) {
                Some(window) => window.thread,
                None => return done(missing(&self.strays, hwnd, FALSE)?),
            }
        };
        // 投函されたキーは機器入力と違い、キーの状態を変えず、繰り返しをまとめない。
        let to = if hwnd.0 == 0 { PostTo::Thread } else { PostTo::Window };
        match posting((encoding, self.code_page), to, Words { message: message.0, wparam: wparam.0, lparam: lparam.0 }).map_err(refused)? {
            Posting::Queued { wparam } => self.send(owner, hwnd, message.0, (wparam, lparam.0)),
            Posting::Dropped => done(missing(&self.strays, hwnd, TRUE)?),
            Posting::Failed(error) => done(Answer::fail(error, FALSE)),
        }
    }

    fn post_to_thread(&self, encoding: Encoding, (id, message, wparam, lparam): (ThreadNumber, MessageNumber, MessageWparam, MessageLparam)) -> Turn {
        if message.0 > LAST_MESSAGE {
            return done(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
        }
        let (wparam, lparam) = (wparam.0, lparam.0);
        let rule = posting((encoding, self.code_page), PostTo::Thread, Words { message: message.0, wparam, lparam }).map_err(refused)?;
        if rule == Posting::Dropped {
            return done(missing(&self.strays, Hwnd(0), TRUE)?);
        }
        let Some(owner) = with_queue(self.ids, self.queues, self.thread, id.0) else {
            return done(Answer::fail(WinError::INVALID_THREAD_ID, FALSE));
        };
        match rule {
            Posting::Queued { wparam } => self.send(owner, Hwnd(0), message.0, (wparam, lparam)),
            Posting::Failed(error) => done(Answer::fail(error, FALSE)),
            Posting::Dropped => Err(Halt::Broken(Broken::State("捨てる投函は先に答えた"))),
        }
    }
}

/// HWND_BROADCAST。
const HWND_BROADCAST: u32 = 0xFFFF;

/// `PostMessageA` と `PostMessageW` (`WIDE` なら W)。
///
/// # 契約
/// - 拒む: `HWND_BROADCAST`、または [`posting`] の拒むメッセージ
/// - 後: [`LAST_MESSAGE`] を超える番号は `INVALID_PARAMETER` で FALSE。無効なウィンドウは `INVALID_WINDOW_HANDLE` で FALSE。投函できないメッセージはその最後のエラーで FALSE。他は持ち主のスレッド (0 なら呼んだスレッド) の列へ積んで起こし TRUE @test(a_posted_message_reaches_the_owners_queue) @test(sake::guests postsys::the_default_host_matches_windows) @test(sake::guests msgwide::the_default_host_matches_windows)
pub struct PostMessage<const WIDE: bool, S>(PhantomData<S>);

impl<const WIDE: bool, S: 'static> Operation for PostMessage<WIDE, S> {
    type Args = (Hwnd, MessageNumber, MessageWparam, MessageLparam);
    type State<'a> = Postal<'a, S>;
    type Ask = QueueAsk;
    type Next = Sending;

    fn start(state: Postal<'_, S>, args: Self::Args) -> Turn {
        state.post(if WIDE { Encoding::Wide } else { Encoding::Ansi }, args)
    }

    fn resume(mut state: Postal<'_, S>, next: Sending, (): ()) -> Turn {
        state.resumed(next)
    }
}

/// `PostThreadMessageA` と `PostThreadMessageW` (`WIDE` なら W)。
///
/// # 契約
/// - 拒む: 投函を測っていない番号
/// - 後: 番号の範囲を外れれば `ERROR_INVALID_PARAMETER`。捨てる番号は、スレッドが無くても `ERROR_INVALID_WINDOW_HANDLE` で TRUE。番号 `id` のスレッドが無いか、メッセージの列をまだ持たなければ `ERROR_INVALID_THREAD_ID` で FALSE。他は `PostMessage` の NULL 宛てと同じ規則で投函する @test(a_thread_without_a_queue_is_not_posted_to) @test(sake::guests queuestat::the_default_host_matches_windows) @test(sake::guests msgstate::the_default_host_matches_windows)
pub struct PostThreadMessage<const WIDE: bool, S>(PhantomData<S>);

impl<const WIDE: bool, S: 'static> Operation for PostThreadMessage<WIDE, S> {
    type Args = (ThreadNumber, MessageNumber, MessageWparam, MessageLparam);
    type State<'a> = Postal<'a, S>;
    type Ask = QueueAsk;
    type Next = Sending;

    fn start(state: Postal<'_, S>, args: Self::Args) -> Turn {
        state.post_to_thread(if WIDE { Encoding::Wide } else { Encoding::Ansi }, args)
    }

    fn resume(mut state: Postal<'_, S>, next: Sending, (): ()) -> Turn {
        state.resumed(next)
    }
}
