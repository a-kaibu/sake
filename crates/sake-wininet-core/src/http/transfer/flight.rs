//! 一つの要求の接続を進める。

use sake_net_core::inet::Endpoint;
use sake_net_core::winsock::Denied;
use sake_net_core::winsock::stream::{Connected, Dial};
use sake_save::Save;
use sake_winapi::error::WinError;

use super::{Goal, Line, Pumped};
use crate::http::Timeouts;
use crate::http::head::Broken;
use crate::http::response::Response;

/// 接続が失敗した訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Fault {
    Timeout,
    CannotConnect,
    Aborted,
    BadResponse,
    Internal,
}

impl Fault {
    /// 最後のエラー。
    const fn error(self) -> WinError {
        match self {
            Self::Timeout => WinError::code::<12002>(),
            Self::CannotConnect => WinError::code::<12029>(),
            Self::Aborted => WinError::code::<12030>(),
            Self::BadResponse => WinError::code::<12152>(),
            Self::Internal => WinError::code::<12004>(),
        }
    }
}

/// 一度に受け取るバイトの数。
const CHUNK: usize = 4096;

/// 進み具合。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Stage {
    /// つなぐのを待つ。`Some` はその時刻に断られる。
    Connecting(Option<u64>),
    /// 送る。
    Writing,
    /// 受け取る。
    Reading,
    /// 受け取り終えて、接続を手放した。
    Released,
    /// 失敗した。
    Failed(Fault),
}

/// 一つの要求の接続。
#[derive(Debug, Save)]
pub struct Flight {
    /// 接続の番号。
    pub(super) socket: u32,
    /// InternetOpen のハンドル。
    pub(super) session: u32,
    pub(super) target: Endpoint,
    /// 送るバイトの全て。
    pub(super) request: Vec<u8>,
    pub(super) written: u32,
    pub(super) stage: Stage,
    /// 受け取った返事。
    pub response: Response,
    pub(super) headless: bool,
    /// 使い回した接続。
    pub(super) reused: bool,
    /// 送り直した。
    pub(super) retried: bool,
    /// 待ちの期限 (ナノ秒)。
    pub(super) deadline: Option<u64>,
    pub(super) timeouts: Timeouts,
    /// InternetQueryDataAvailable が答えた。
    pub asked: bool,
}

fn after(now: u64, millis: u32) -> u64 {
    now.saturating_add(u64::from(millis).saturating_mul(1_000_000))
}

impl Flight {
    pub(super) fn connect(&mut self, line: &mut Line<'_>) {
        let owner = line.owner(self.socket);
        line.changed = true;
        self.stage = match line.net.connect(owner, Dial { to: self.target, now: line.now }) {
            Ok(Connected::Joined) => Stage::Writing,
            Ok(Connected::Dialing) => Stage::Connecting(None),
            Ok(Connected::FailedAt { at, .. }) => Stage::Connecting(Some(at)),
            Err(_) => Stage::Failed(Fault::CannotConnect),
        };
    }

    /// 返事の後も接続を使える。
    pub(super) fn keeps(&self) -> bool {
        let Some(head) = self.response.head() else { return false };
        let closes = head.value(b"connection").is_some_and(|value| value.eq_ignore_ascii_case(b"close"));
        head.version.eq_ignore_ascii_case(b"HTTP/1.1") && !closes && self.response.framed() && !self.response.surplus()
    }

    /// 閉じて、つなぎ直して初めから送る。
    fn again(&mut self, line: &mut Line<'_>, made: &mut u32) {
        line.close(self.socket);
        *made = made.saturating_add(1);
        self.socket = *made;
        self.written = 0;
        self.response = Response::new(self.headless);
        self.reused = false;
        self.connect(line);
    }

    /// 失敗にする。
    fn fail(&mut self, line: &mut Line<'_>, fault: Fault) {
        line.close(self.socket);
        self.stage = Stage::Failed(fault);
    }

    pub(super) fn pump(&mut self, line: &mut Line<'_>, goal: Goal, made: &mut u32) -> Result<Pumped, Broken> {
        loop {
            match self.stage {
                Stage::Failed(fault) => return Ok(Pumped::Failed(fault.error())),
                Stage::Released => return Ok(Pumped::Done),
                Stage::Connecting(refused_at) => match refused_at {
                    Some(at) if line.now >= at => self.fail(line, Fault::CannotConnect),
                    Some(at) => return Ok(Pumped::Blocked(Some(at))),
                    None => {
                        let owner = line.owner(self.socket);
                        if line.net.dialing(owner) {
                            let deadline = *self.deadline.get_or_insert(after(line.now, self.timeouts.connect));
                            if line.now < deadline {
                                return Ok(Pumped::Blocked(Some(deadline)));
                            }
                            self.fail(line, Fault::Timeout);
                        } else if line.net.failure_by_now(owner, line.now).is_some() {
                            self.fail(line, Fault::CannotConnect);
                        } else {
                            self.deadline = None;
                            self.stage = Stage::Writing;
                        }
                    }
                },
                Stage::Writing => {
                    let owner = line.owner(self.socket);
                    let rest = self.request.get(sake_num::host_len(self.written)..);
                    let Some(rest) = rest.filter(|rest| !rest.is_empty()) else {
                        self.stage = Stage::Reading;
                        continue;
                    };
                    match line.net.send(owner, rest) {
                        Ok(sent) => {
                            line.changed = true;
                            self.written = self.written.saturating_add(sake_num::len32(sent).ok_or(Broken::Unmeasured)?);
                        }
                        Err(Denied::WouldBlock) => return Ok(Pumped::Blocked(None)),
                        Err(_) if self.reused => self.again(line, made),
                        Err(_) => self.fail(line, Fault::Aborted),
                    }
                }
                Stage::Reading => {
                    if self.reached(goal) {
                        self.deadline = None;
                        return Ok(Pumped::Done);
                    }
                    if let Some(blocked) = self.receive(line, made)? {
                        return Ok(blocked);
                    }
                }
            }
        }
    }

    const fn reached(&self, goal: Goal) -> bool {
        self.response.finished()
            || match goal {
                Goal::Head => self.response.head().is_some(),
                Goal::Body(length) => self.response.available() >= length,
                Goal::Some => self.response.available() > 0,
            }
    }

    /// 届いた分を一度受け取る。待つなら `Some`。
    fn receive(&mut self, line: &mut Line<'_>, made: &mut u32) -> Result<Option<Pumped>, Broken> {
        let owner = line.owner(self.socket);
        let mut chunk = [0; CHUNK];
        let outcome = match line.net.receive(owner, &mut chunk, false) {
            Ok(0) => self.response.close(),
            Ok(length) => {
                line.changed = true;
                self.deadline = None;
                self.response.push(chunk.get(..length).ok_or(Broken::Unmeasured)?)
            }
            Err(Denied::WouldBlock) => {
                let deadline = *self.deadline.get_or_insert(after(line.now, self.timeouts.receive));
                if line.now < deadline {
                    return Ok(Some(Pumped::Blocked(Some(deadline))));
                }
                self.fail(line, Fault::Timeout);
                return Ok(None);
            }
            Err(_) => {
                self.fail(line, Fault::Aborted);
                return Ok(None);
            }
        };
        match outcome {
            Ok(()) => {}
            Err(Broken::Empty) if !self.retried => {
                self.retried = true;
                self.again(line, made);
            }
            Err(Broken::Empty) => self.fail(line, Fault::BadResponse),
            Err(Broken::Chunk) => self.fail(line, Fault::Internal),
            Err(Broken::Unmeasured) => return Err(Broken::Unmeasured),
        }
        Ok(None)
    }
}
