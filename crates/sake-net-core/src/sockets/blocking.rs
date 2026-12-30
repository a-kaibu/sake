//! 待つソケットの呼び出し (connect・accept・send・recv・sendto・recvfrom・select) の、止め方と続け方。
//!
//! 止まるスレッドは自分の鈴で待ち、通信の表が変わるたびに起きて確かめ直す。Windows 実機 (guest/winwait.golden) で測った、
//! 待っている間にソケットを閉じたときの答えは、recv が WSAECONNABORTED、accept と UDP の recvfrom が WSAEINTR、connect が
//! WSAENOTSOCK。

use sake_kernel32_core::handles::{Handle, SocketKey};
use sake_save::Save;
use sake_winapi::args::SocketHandle;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Step};

use super::select::{self, Selection};
use super::{Opened, Winsock, connect, datagram, destination, failed, stream};
use crate::cases::Ws2_32Case;
use crate::inet::Endpoint;
use crate::socket::{Family, Lookup};
use crate::winsock::stream::{Failure, Filling};

/// 待つ呼び出しが外へ頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketAsk {
    /// 通信の表を変えたので、待っている全てのスレッドを起こす。
    Ring,
    /// 通信の表が変わるか、期限 (ナノ秒) まで待つ。
    Wait(Option<u64>),
    /// プログラムがソケットを作ったことを覚える。
    Made,
}

impl Ask for SocketAsk {
    type Reply = ();
}

/// 続ける呼び出し。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Call {
    /// `at` (ナノ秒) に理由 `failure` で失敗する接続。
    Connect {
        /// 失敗が分かる時刻。
        at: u64,
        /// 失敗の理由。
        failure: Failure,
    },
    /// 受け付け。
    Accept {
        /// 相手の番地の入れ物。
        name: Va,
        /// その長さの入れ物。
        length: Va,
    },
    /// 送り。
    Send {
        /// 中身。
        data: Va,
        /// 長さ。
        len: u32,
    },
    /// 受け。
    Receive {
        /// 入れ物。
        data: Va,
        /// 埋まり具合。
        filling: Filling,
        /// MSG_PEEK。
        keep: bool,
    },
    /// 集合を見る (select)。[`Waiting`] のソケットは集合の初めのもの。
    Select(Selection),
    /// UDP の受け。
    ReceiveFrom {
        /// 入れ物。
        data: Va,
        /// 長さ。
        len: u32,
        /// MSG_PEEK。
        keep: bool,
        /// 送り手の番地の入れ物 (0 なら書かない)。
        name: Va,
        /// その長さの入れ物。
        name_length: Va,
    },
    /// 呼ぶ側の返事を待つ、外への接続。
    Dialing,
}

/// 呼び出し一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Waiting {
    /// 呼び出したソケットの番号。
    pub socket: u32,
    /// そのソケットの通し番号。
    pub key: SocketKey,
    /// 続ける呼び出し。
    pub call: Call,
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 答える。
    Finish(Answer),
    /// 呼び出しを試す。
    Attempt(Waiting),
    /// 表が変わったので起こしてから、答える。
    Changed(Answer),
}

/// 呼び出しの一度の試み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 答えが出た。
    Done(Answer),
    /// 受け付けたソケットを返す。作ったソケットを覚えてから、待っているスレッドを起こす。
    Accepted(Answer),
    /// 待つ。
    Wait(Call),
}

/// 一度の試みの結果と、表を変えたか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tried {
    /// 結果。
    pub outcome: Outcome,
    /// 通信の表を変えた (待っているスレッドを起こす)。
    pub changed: bool,
}

impl Tried {
    /// 表を変えずに答える。
    #[must_use]
    pub const fn done(answer: Answer) -> Self {
        Self { outcome: Outcome::Done(answer), changed: false }
    }

    /// 表を変えて答える。
    #[must_use]
    pub const fn changing(answer: Answer) -> Self {
        Self { outcome: Outcome::Done(answer), changed: true }
    }

    /// 表を変えずに待つ。
    #[must_use]
    pub const fn wait(call: Call) -> Self {
        Self { outcome: Outcome::Wait(call), changed: false }
    }
}

/// 待つ関数の借りる状態。
pub struct Blocking<'a> {
    /// ソケットの状態。
    pub winsock: Winsock<'a>,
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// いまの時刻 (ナノ秒)。
    pub now: u64,
}

/// 負の長さか、長さがあるのに NULL の入れ物か。
#[must_use]
pub(super) const fn bad_buffer(data: Va, length: u32) -> bool {
    length.cast_signed() < 0 || (data.get() == 0 && length != 0)
}

/// 呼び出しを終える一手。
pub type Flow = Step<SocketAsk, Next>;

/// 答え `answer` を、表を変えていれば起こしてから返す。
#[must_use]
pub(super) const fn told_after(answer: Answer, changed: bool) -> Flow {
    if changed { Step::Ask(SocketAsk::Ring, Next::Finish(answer)) } else { Step::Done(answer) }
}

impl Blocking<'_> {
    /// 番号 `socket` のソケットで `then` を続ける。引けなければ、そのエラーを答える。
    ///
    /// # Errors
    ///
    /// 番号を引けない使い方と、`then` の扱わない使い方。
    pub(super) fn with_opened(&mut self, socket: SocketHandle, then: impl FnOnce(&mut Self, Opened) -> Result<Flow, Halt>) -> Result<Flow, Halt> {
        match self.winsock.opened(socket.0)? {
            Ok(opened) => then(self, opened),
            Err(error) => Ok(Step::Done(failed(error))),
        }
    }

    /// AF_INET のソケットの宛先 `(address, length)`。AF_INET6 のソケットは扱わない。
    ///
    /// # Errors
    ///
    /// AF_INET6 のソケットと、読めない宛先。
    pub(super) fn inet_destination(&mut self, family: Family, to: (Va, u32)) -> Result<Result<Endpoint, WinError>, Halt> {
        if family == Family::Inet6 {
            return Err(Halt::Refused(Ws2_32Case::UnmeasuredInet6Name.into()));
        }
        destination(&mut self.guest, to)
    }

    /// ソケット `key` が待たないソケットか。
    ///
    /// # Errors
    ///
    /// 覚えが無い。
    pub(super) fn nonblocking(&mut self, key: SocketKey) -> Result<bool, Halt> {
        Ok(self.winsock.entry(key)?.nonblocking)
    }

    /// 呼び出し `waiting` を一度試す。
    fn attempt(&mut self, waiting: &Waiting) -> Result<Tried, Halt> {
        let key = waiting.key;
        match waiting.call.clone() {
            Call::Connect { at, failure } => Ok(connect::timed_out(self, at, failure)),
            Call::Dialing => Ok(connect::dialing(self, key)),
            Call::Accept { name, length } => connect::accepting(self, key, (name, length)),
            Call::Send { data, len } => stream::sending(self, key, (data, len)),
            Call::Receive { data, filling, keep } => stream::receiving(self, key, data, (filling, keep)),
            Call::ReceiveFrom { data, len, keep, name, name_length } => datagram::receiving(self, key, datagram::Attempt { data, len, keep, name: (name, name_length) }),
            Call::Select(selection) => select::selecting(self, selection),
        }
    }

    /// 呼び出し `waiting` を試し、待つなら鈴を待つ頼みにする。
    ///
    /// # Errors
    ///
    /// 呼び出しの扱わない使い方。
    pub(super) fn run(&mut self, waiting: Waiting) -> Result<Flow, Halt> {
        let Tried { outcome, changed } = self.attempt(&waiting)?;
        let call = match outcome {
            Outcome::Done(answer) => return Ok(told_after(answer, changed)),
            Outcome::Accepted(answer) => return Ok(Step::Ask(SocketAsk::Made, Next::Changed(answer))),
            Outcome::Wait(call) => call,
        };
        let again = Next::Attempt(Waiting { call: call.clone(), ..waiting });
        if changed {
            return Ok(Step::Ask(SocketAsk::Ring, again));
        }
        let deadline = match call {
            Call::Connect { at, .. } => Some(at),
            Call::Select(ref selection) => select::wakes_at(self, selection),
            Call::Accept { .. } | Call::Send { .. } | Call::Receive { .. } | Call::ReceiveFrom { .. } | Call::Dialing => None,
        };
        Ok(Step::Ask(SocketAsk::Wait(deadline), again))
    }

    /// 待っていた呼び出しの続き。ソケットが閉じていれば、呼び出しの種類ごとのエラー。
    ///
    /// # Errors
    ///
    /// 閉じたソケットの送りと、呼び出しの扱わない使い方。
    fn retry(&mut self, waiting: Waiting) -> Result<Flow, Halt> {
        let handle = Handle(waiting.socket);
        let held = self.winsock.held(handle);
        let open = matches!(self.winsock.table.lookup(handle, held), Lookup::Open(key) if key == waiting.key);
        // select は閉じたソケットを自分で数える。
        if !open {
            let error = match waiting.call {
                Call::Connect { .. } | Call::Dialing => Some(WinError::WSA_NOT_SOCKET),
                Call::Accept { .. } | Call::ReceiveFrom { .. } => Some(WinError::WSA_INTERRUPTED),
                Call::Receive { .. } => Some(WinError::WSA_CONNECTION_ABORTED),
                Call::Select(_) => None,
                Call::Send { .. } => return Err(Halt::Refused(Ws2_32Case::SocketHandleClosed.into())),
            };
            if let Some(error) = error {
                return Ok(Step::Done(failed(error)));
            }
        }
        self.run(waiting)
    }

    /// 頼みが済んだ後の一手。
    ///
    /// # Errors
    ///
    /// 呼び出しの扱わない使い方。
    pub(crate) fn proceed(&mut self, next: Next) -> Result<Flow, Halt> {
        match next {
            Next::Finish(answer) => Ok(Step::Done(answer)),
            Next::Changed(answer) => Ok(told_after(answer, true)),
            Next::Attempt(waiting) => self.retry(waiting),
        }
    }
}

/// 待つ関数の [`sake_winapi::step::Operation`] を、始め方 `$start` で作る。
macro_rules! blocking {
    ($(#[$doc:meta])* $name:ident, $args:ty, $start:path) => {
        $(#[$doc])*
        pub struct $name;

        impl sake_winapi::step::Operation for $name {
            type Args = $args;
            type State<'a> = $crate::sockets::blocking::Blocking<'a>;
            type Ask = $crate::sockets::blocking::SocketAsk;
            type Next = $crate::sockets::blocking::Next;

            fn start(mut state: Self::State<'_>, args: Self::Args) -> Result<$crate::sockets::blocking::Flow, sake_winapi::step::Halt> {
                $start(&mut state, args)
            }

            fn resume(mut state: Self::State<'_>, next: Self::Next, (): ()) -> Result<$crate::sockets::blocking::Flow, sake_winapi::step::Halt> {
                state.proceed(next)
            }
        }
    };
}
pub(crate) use blocking;
