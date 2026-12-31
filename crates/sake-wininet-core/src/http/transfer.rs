//! 要求を送って返事を受け取る接続。通信の表 ([`Machine`]) の上で、進めるところまで進める。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md)。接続は相手と InternetOpen のハンドルごとに使い回す。使い回す前に相手が閉じたか
//! 読み残しがあれば捨てて、つなぎ直す。何も受け取らずに閉じられたら一度だけ送り直す。

use kome::ProcessId;
use sake_kernel32_core::handles::NetOwner;
use sake_net_core::winsock::{Denied, Machine};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::error::WinError;

use super::Timeouts;
use super::head::Broken;
use super::response::Response;
use super::status::Event;

mod destination;
mod fault;
mod flight;
mod keeping;

pub use destination::Destination;
pub use flight::Flight;
pub use keeping::Keeping;
use flight::Stage;

/// 使い回せる接続。
#[derive(Clone, Debug, Save)]
struct Idle {
    socket: u32,
    session: u32,
    target: Destination,
}

/// プロセスの要求の接続。
#[derive(Debug, Default, Save)]
pub struct Exchanges {
    /// 要求のハンドルごとの接続。
    flights: BTreeMap<u32, Flight>,
    idle: Vec<Idle>,
    /// 配った接続の番号の数。
    made: u32,
    /// 名前を引いたことのある相手。
    known: BTreeMap<Vec<u8>, ()>,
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

impl Exchanges {
    /// 要求 `request` の接続。
    #[must_use]
    pub fn flight(&mut self, request: u32) -> Option<&mut Flight> {
        self.flights.get_mut(&request)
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
            socket, session, target, addresses: Vec::new(), request: bytes, written: 0, stage: Stage::Writing, response: Response::new(headless), headless,
            reused: reused.is_some(), retried: false, deadline: None, timeouts, asked: false, held: false, keeping: None, events: Vec::new(), announcing: false,
        };
        if reused.is_none() {
            flight.depart(line, &mut self.known);
        }
        self.flights.insert(request, flight);
        true
    }

    /// 要求 `request` に、通信しない返事を持たせる。
    ///
    /// # 契約
    /// - 後: どこまで進めても通信せず、覚えた本文を読み出せる @test(a_replayed_answer_needs_no_connection)
    pub fn replay(&mut self, line: &mut Line<'_>, request: u32, journey: Journey, response: Response) {
        self.drop_flight(line, request);
        let Journey { session, target, timeouts, .. } = journey;
        self.flights.insert(request, Flight::replayed(session, target, response, timeouts));
    }

    /// 要求 `request` の接続を `goal` まで進める。要求が無ければ `None`。
    ///
    /// # 契約
    /// - 後: 受け取り終えた接続は、使い回せれば手放し、使い回せなければ閉じる。繰り返し呼んでも同じ答え @test(exchanges_reuse_the_connection)
    pub fn pump(&mut self, line: &mut Line<'_>, request: u32, goal: Goal) -> Option<Result<Pumped, Broken>> {
        let flight = self.flights.get_mut(&request)?;
        let pumped = flight.pump(line, goal, &mut self.made);
        if flight.stage == Stage::Reading && flight.response.finished() {
            let idle = Idle { socket: flight.socket, session: flight.session, target: flight.target.clone() };
            flight.stage = Stage::Released;
            if flight.held {
            } else if flight.keeps() {
                self.idle.push(idle);
            } else {
                flight.shut(line);
            }
        }
        Some(pumped)
    }

    /// 要求 `request` の接続の、まだ知らせていないことを取り出す。
    pub(crate) fn take_events(&mut self, request: u32) -> Vec<Event> {
        match self.flights.get_mut(&request) {
            Some(flight) => core::mem::take(&mut flight.events),
            None => Vec::new(),
        }
    }

    /// 要求 `request` の接続を捨てる。受け取り終えていなければ閉じる。閉じるまでに起きたことでまだ知らせていないものを返す。
    pub fn drop_flight(&mut self, line: &mut Line<'_>, request: u32) -> Vec<Event> {
        let Some(mut flight) = self.flights.remove(&request) else { return Vec::new() };
        if flight.stage != Stage::Released {
            flight.abandon(line);
        } else if flight.held {
            line.close(flight.socket);
        }
        flight.events
    }

    /// 要求 `request` の接続を使い回しに出さず、要求が捨てるまで持つ。
    pub fn hold(&mut self, request: u32) {
        let Some(flight) = self.flights.get_mut(&request) else { return };
        flight.held = true;
        let socket = flight.socket;
        self.idle.retain(|idle| idle.socket != socket);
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
    pub target: Destination,
    /// 送るバイト。
    pub bytes: Vec<u8>,
    /// HEAD の要求。
    pub headless: bool,
    /// 時間切れ。
    pub timeouts: Timeouts,
}
