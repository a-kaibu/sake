//! 要求を送って返事を受け取る接続。通信の表 ([`Machine`]) の上で、進めるところまで進める。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md)。接続は相手と InternetOpen のハンドルごとに使い回す。使い回す前に相手が閉じたか
//! 読み残しがあれば捨てて、つなぎ直す。何も受け取らずに閉じられたら一度だけ送り直す。

use kome::ProcessId;
use sake_kernel32_core::handles::NetOwner;
use sake_net_core::inet::Endpoint;
use sake_net_core::winsock::stream::{Connected, Dial};
use sake_net_core::winsock::{Denied, Machine};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::error::WinError;

use super::Timeouts;
use super::head::Broken;
use super::response::Response;

/// 接続が失敗した訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Fault {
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
enum Stage {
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
    socket: u32,
    /// InternetOpen のハンドル。
    session: u32,
    target: Endpoint,
    /// 送るバイトの全て。
    request: Vec<u8>,
    written: u32,
    stage: Stage,
    /// 受け取った返事。
    pub response: Response,
    headless: bool,
    /// 使い回した接続。
    reused: bool,
    /// 送り直した。
    retried: bool,
    /// 待ちの期限 (ナノ秒)。
    deadline: Option<u64>,
    timeouts: Timeouts,
    /// InternetQueryDataAvailable が答えた。
    pub asked: bool,
}

/// 使い回せる接続。
#[derive(Clone, Copy, Debug, Save)]
struct Idle {
    socket: u32,
    session: u32,
    target: Endpoint,
}

/// プロセスの要求の接続。
#[derive(Debug, Default, Save)]
pub struct Exchanges {
    /// 要求のハンドルごとの接続。
    flights: BTreeMap<u32, Flight>,
    idle: Vec<Idle>,
    /// 配った接続の番号の数。
    made: u32,
    /// 実機ならキャッシュに入る URL (INTERNET_FLAG_NO_CACHE_WRITE の無い要求)。
    cached: BTreeMap<Vec<u8>, ()>,
}

/// 進めた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pumped {
    /// 目当てに届いた。
    Done,
    /// 通信の表が変わるか期限まで待つ。
    Blocked(Option<u64>),
    /// 失敗した。
    Failed(WinError),
}

/// どこまで受け取るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// 見出し。
    Head,
    /// 本文がこのバイト数か、終わりまで。
    Body(usize),
    /// 本文が少しでも。
    Some,
}

/// 通信の表と、表で使う持ち主のプロセスと時刻。
pub struct Line<'a> {
    /// 通信の表。
    pub net: &'a mut Machine<NetOwner>,
    /// 呼んだプロセス。
    pub process: ProcessId,
    /// 今の時刻 (ナノ秒)。
    pub now: u64,
    /// 表を変えた。
    pub changed: bool,
}

impl Line<'_> {
    const fn owner(&self, socket: u32) -> NetOwner {
        NetOwner::Internet(self.process, socket)
    }

    /// 接続を閉じる。
    pub fn close(&mut self, socket: u32) {
        let owner = self.owner(socket);
        self.net.close(owner);
        self.changed = true;
    }

    /// 相手が開いていて、読み残しが無い。
    fn fresh(&mut self, socket: u32) -> bool {
        let owner = self.owner(socket);
        matches!(self.net.receive(owner, &mut [0], true), Err(Denied::WouldBlock))
    }
}

fn after(now: u64, millis: u32) -> u64 {
    now.saturating_add(u64::from(millis).saturating_mul(1_000_000))
}

impl Exchanges {
    /// 要求 `request` の接続。
    #[must_use]
    pub fn flight(&mut self, request: u32) -> Option<&mut Flight> {
        self.flights.get_mut(&request)
    }

    /// 実機ならこの URL の返事がキャッシュにある。
    #[must_use]
    pub fn cached(&self, url: &[u8]) -> bool {
        self.cached.contains_key(url)
    }

    /// `url` の返事をキャッシュに入れたことにする。
    pub fn cache(&mut self, url: Vec<u8>) {
        self.cached.insert(url, ());
    }

    /// 接続の番号を配る。番号が尽きれば `None`。
    fn number(&mut self) -> Option<u32> {
        self.made = self.made.checked_add(1)?;
        Some(self.made)
    }

    /// 要求 `request` の送信を始める。番号が尽きれば偽。
    ///
    /// # 契約
    /// - 後: 相手と `session` の同じ、閉じられていない手放した接続を使い回し、無ければつなぐ @test(exchanges_reuse_the_connection)
    pub fn start(&mut self, line: &mut Line<'_>, request: u32, journey: Journey) -> bool {
        self.drop_flight(line, request);
        let Journey { session, target, bytes, headless, timeouts } = journey;
        let mut reused = None;
        while let Some(at) = self.idle.iter().position(|idle| idle.session == session && idle.target == target) {
            let idle = self.idle.remove(at);
            if line.fresh(idle.socket) {
                reused = Some(idle.socket);
                break;
            }
            line.close(idle.socket);
        }
        let Some(socket) = reused.or_else(|| self.number()) else { return false };
        let mut flight = Flight {
            socket, session, target, request: bytes, written: 0, stage: Stage::Writing, response: Response::new(headless), headless,
            reused: reused.is_some(), retried: false, deadline: None, timeouts, asked: false,
        };
        if reused.is_none() {
            flight.connect(line);
        }
        self.flights.insert(request, flight);
        true
    }

    /// 要求 `request` の接続を `goal` まで進める。要求が無ければ `None`。
    ///
    /// # 契約
    /// - 後: 受け取り終えた接続は、使い回せれば手放し、使い回せなければ閉じる。繰り返し呼んでも同じ答え @test(exchanges_reuse_the_connection)
    pub fn pump(&mut self, line: &mut Line<'_>, request: u32, goal: Goal) -> Option<Result<Pumped, Broken>> {
        let flight = self.flights.get_mut(&request)?;
        let pumped = flight.pump(line, goal, &mut self.made);
        if flight.stage == Stage::Reading && flight.response.finished() {
            let idle = Idle { socket: flight.socket, session: flight.session, target: flight.target };
            flight.stage = Stage::Released;
            if flight.keeps() {
                self.idle.push(idle);
            } else {
                line.close(idle.socket);
            }
        }
        Some(pumped)
    }

    /// 要求 `request` の接続を捨てる。受け取り終えていなければ閉じる。
    pub fn drop_flight(&mut self, line: &mut Line<'_>, request: u32) {
        if let Some(flight) = self.flights.remove(&request)
            && flight.stage != Stage::Released
        {
            line.close(flight.socket);
        }
    }

    /// InternetOpen のハンドル `session` の手放した接続を閉じる。
    pub fn drop_session(&mut self, line: &mut Line<'_>, session: u32) {
        while let Some(at) = self.idle.iter().position(|idle| idle.session == session) {
            line.close(self.idle.remove(at).socket);
        }
    }
}

/// 送る要求。
#[derive(Debug)]
pub struct Journey {
    /// InternetOpen のハンドル。
    pub session: u32,
    /// 相手。
    pub target: Endpoint,
    /// 送るバイト。
    pub bytes: Vec<u8>,
    /// HEAD の要求。
    pub headless: bool,
    /// 時間切れ。
    pub timeouts: Timeouts,
}

impl Flight {
    fn connect(&mut self, line: &mut Line<'_>) {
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
    fn keeps(&self) -> bool {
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

    fn pump(&mut self, line: &mut Line<'_>, goal: Goal, made: &mut u32) -> Result<Pumped, Broken> {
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
