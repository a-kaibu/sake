//! 一つの要求の接続を進める。

use sake_net_core::inet::Endpoint;
use sake_net_core::inet::outbound::Secure;
use sake_net_core::winsock::Denied;
use sake_net_core::winsock::resolve::Found;
use sake_net_core::winsock::stream::{Connected, Dial};
use sake_save::Save;

use super::fault::Fault;
use super::{Destination, Goal, Line, Pumped};
use crate::http::Timeouts;
use crate::http::cache::Stored;
use crate::http::head::Broken;
use crate::http::response::Response;

/// 一度に受け取るバイトの数。
const CHUNK: usize = 4096;

/// 進み具合。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Stage {
    /// 名前を引く答えを待つ (通信の表の問いの番号)。
    Resolving(u64),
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
    pub(super) target: Destination,
    /// 試していない番地 (先頭が今の相手)。
    pub(super) addresses: Vec<[u8; 4]>,
    /// 送るバイトの全て。
    pub(super) request: Vec<u8>,
    pub(super) written: u32,
    pub(super) stage: Stage,
    /// 受け取った返事。
    pub response: Response,
    pub(super) headless: bool,
    /// 使い回した接続。
    pub(super) reused: bool,
    /// 使い回しに出さず、要求が捨てるまで持つ。
    pub(super) held: bool,
    /// 送り直した。
    pub(super) retried: bool,
    /// 待ちの期限 (ナノ秒)。
    pub(super) deadline: Option<u64>,
    pub(super) timeouts: Timeouts,
    /// InternetQueryDataAvailable が答えた。
    pub asked: bool,
    /// 本文を読み切ったら覚える返事。
    pub(super) keeping: Option<Box<Keeping>>,
}

/// 本文を読み切ったら覚える返事。
#[derive(Debug, Save)]
pub struct Keeping {
    /// 覚える URL。
    pub url: Vec<u8>,
    /// 本文の無い覚え。
    pub entry: Stored,
    /// 読み出した本文。
    pub body: Vec<u8>,
}

fn after(now: u64, millis: u32) -> u64 {
    now.saturating_add(u64::from(millis).saturating_mul(1_000_000))
}

impl Flight {
    /// 通信しない返事。
    pub(super) const fn replayed(session: u32, target: Destination, response: Response, timeouts: Timeouts) -> Self {
        Self {
            socket: 0, session, target, addresses: Vec::new(), request: Vec::new(), written: 0, stage: Stage::Released, response, headless: false,
            reused: false, held: false, retried: false, deadline: None, timeouts, asked: false, keeping: None,
        }
    }

    /// 本文を `room` バイトまで読み出す。
    pub fn take(&mut self, room: usize) -> Vec<u8> {
        let bytes = self.response.take(room);
        if let Some(keeping) = &mut self.keeping {
            keeping.body.extend_from_slice(&bytes);
        }
        bytes
    }

    /// この返事の本文を読み切ったら `url` に覚える。
    pub fn keep(&mut self, url: Vec<u8>, entry: Stored) {
        self.keeping = Some(Box::new(Keeping { url, entry, body: Vec::new() }));
    }

    /// 本文の終わりまで読み出していれば、覚える返事を一度だけ渡す。
    pub fn kept(&mut self) -> Option<Keeping> {
        if !self.response.drained() {
            return None;
        }
        self.keeping.take().map(|keeping| *keeping)
    }

    /// 相手の番地を決めて、つなぎ始める。
    ///
    /// # 契約
    /// - 後: よその名前は呼ぶ側が引くまで待つ。空の区切り (`a..b`) のある名前は 123、外との通信を引き受けていなければ 12007 @test(a_name_is_looked_up_and_its_addresses_are_tried)
    pub(super) fn depart(&mut self, line: &mut Line<'_>) {
        if let Some(address) = self.target.literal() {
            self.addresses = vec![address];
            self.connect(line);
        } else if self.target.host.windows(2).any(|pair| pair == b"..") {
            self.stage = Stage::Failed(Fault::InvalidName);
        } else if line.net.networked() {
            self.stage = Stage::Resolving(line.net.look_up(self.target.host.clone()));
        } else {
            self.stage = Stage::Failed(Fault::NameNotResolved);
        }
    }

    fn connect(&mut self, line: &mut Line<'_>) {
        let Some(&address) = self.addresses.first() else {
            self.stage = Stage::Failed(Fault::CannotConnect);
            return;
        };
        let owner = line.owner(self.socket);
        line.changed = true;
        let to = Endpoint { address, port: self.target.port };
        let dial = Dial { to, now: line.now };
        let connected = if self.target.secure {
            let Ok(name) = core::str::from_utf8(&self.target.host) else {
                self.stage = Stage::Failed(Fault::InvalidName);
                return;
            };
            line.net.connect_secure(owner, dial, Secure { name: name.to_owned(), ignored: self.target.ignored })
        } else {
            line.net.connect(owner, dial)
        };
        self.stage = match connected {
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

    /// 名前の答えを受ける。この機械に外への IPv6 は無いので、IPv4 の番地の無い名前は 12007。
    fn resolved(&mut self, line: &mut Line<'_>, found: Found) {
        if found.four.is_empty() {
            self.stage = Stage::Failed(Fault::NameNotResolved);
            return;
        }
        self.addresses = found.four;
        self.connect(line);
    }

    /// 今の番地につながらなければ次の番地を試し、無ければ失敗にする。
    fn unreachable(&mut self, line: &mut Line<'_>, made: &mut u32, fault: Fault) {
        if self.addresses.len() > 1 {
            self.addresses.remove(0);
            self.deadline = None;
            self.again(line, made);
        } else {
            self.fail(line, fault);
        }
    }

    /// 受け取り終える前に捨てる。
    pub(super) fn abandon(&self, line: &mut Line<'_>) {
        if let Stage::Resolving(lookup) = self.stage {
            line.net.forget_lookup(lookup);
        }
        line.close(self.socket);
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
                Stage::Resolving(lookup) => match line.net.answer_of(lookup) {
                    Some(found) => self.resolved(line, found),
                    None => return Ok(Pumped::Blocked(None)),
                },
                Stage::Connecting(refused_at) => match refused_at {
                    Some(at) if line.now >= at => self.unreachable(line, made, Fault::CannotConnect),
                    Some(at) => return Ok(Pumped::Blocked(Some(at))),
                    None => {
                        let owner = line.owner(self.socket);
                        if line.net.dialing(owner) {
                            let deadline = *self.deadline.get_or_insert(after(line.now, self.timeouts.connect));
                            if line.now < deadline {
                                return Ok(Pumped::Blocked(Some(deadline)));
                            }
                            self.unreachable(line, made, Fault::Timeout);
                        } else if let Some(why) = line.net.distrust_of(owner) {
                            // 証明書は相手のものなので、別の番地は試さない
                            self.fail(line, Fault::Distrusted(why));
                        } else if line.net.failure_by_now(owner, line.now).is_some() {
                            self.unreachable(line, made, Fault::CannotConnect);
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
