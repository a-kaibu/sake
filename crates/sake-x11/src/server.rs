//! サーバー: 接続、資源、要求の実行。
//!
//! 一つの接続には、まず接続の始め ([`setup`](self::setup))、続けて要求の列が届く。届いた切れ目はどこでもよい。
//! 返事・誤り・出来事は接続ごとに溜まり、[`Server::take`] で取り出す。

use sake_num::{Absent, OrAbsent as _};
mod configure;
mod colormap;
mod crossing;
mod focus;
mod grab;
mod draw;
mod extension;
mod fail;
mod id;
mod image;
mod line;
mod input;
mod property;
mod query;
mod request;
mod resource;
mod scene;
mod selection;
mod send;
mod setup;
mod window;

use sake_geom::Size;
use sake_ordered::BTreeMap as Map;

use self::fail::{Code, Fail};
use self::id::WindowId;
use self::resource::Resources;
use self::window::{Window, Windows};
use crate::atom::Atoms;
use crate::wire::{Fields, Order, Writer, pad};

/// 一番上のウィンドウの番号。
const ROOT: WindowId = WindowId(0x0000_0100);
/// 始めからある色の表。
const COLORMAP: u32 = 0x0000_0020;
/// 根のウィンドウの見た目。
const VISUAL: u32 = 0x0000_0021;
/// 接続ごとに持てる番号の下位のビット。
const RESOURCE_MASK: u32 = 0x001F_FFFF;
/// 接続の番号を置くビットの位置。
const RESOURCE_SHIFT: u32 = 21;
/// 一度に持てる接続の数 (番号の上位 3 ビットは 0)。
const CLIENTS: u32 = 255;

/// 接続の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Client(u32);

/// 扱わない要求か使い方。サーバーは返事を作らないので、続けると本物と違う画面になる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsupported {
    /// この番号の要求。
    Request(u8),
    /// この番号の要求の、扱わない引数。
    Argument(u8),
    /// この出来事を受けると選んだ接続があるのに、起こせない。
    Event(u8),
}

/// 接続はもう無いか、閉じるしかない (接続の始めが読めない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gone;

/// 接続の進み具合。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// 接続の始めを待つ。
    Greeting,
    /// 要求を受ける。
    Open(Order),
}

#[derive(Debug)]
struct Connection {
    phase: Phase,
    /// 届いたが、まだ一つ分に足りないバイト。
    pending: Vec<u8>,
    /// クライアントへ送るバイト。
    outgoing: Vec<u8>,
    /// 受けた要求の数の下位 16 ビット。
    sequence: u16,
    /// 他の接続がサーバーを掴んでいるので、実行を待っている。
    held: bool,
    /// 掴まれている間に閉じた。放されたら後始末をする。
    leaving: bool,
    /// BIG-REQUESTS を有効にした。
    long_requests: bool,
    /// 上限を超えた要求の、まだ届いていない捨てるバイト数。
    discarding: usize,
}

/// X サーバー。
#[derive(Debug)]
pub struct Server {
    screen: Size<u16>,
    atoms: Atoms,
    clients: Map<Client, Connection>,
    windows: Windows,
    resources: Resources,
    pointer: input::Pointer,
    focus: focus::InputFocus,
    /// ポインタとキーボードの掴み。
    grabs: grab::Grabs,
    /// `GrabServer` でサーバーを掴んでいる接続。他の接続の要求は、放されるまで実行しない。
    grab: Option<Client>,
    selections: selection::Selections,
    /// 出来事の時刻 (ミリ秒)。
    time: u32,
}

impl Server {
    /// 画面の大きさ `screen` のサーバー。
    #[must_use]
    pub fn new(screen: Size<u16>) -> Server {
        Server { screen, atoms: Atoms::new(), clients: Map::new(), windows: Windows::new(screen), resources: Resources::default(), pointer: input::Pointer::centre(screen), focus: focus::InputFocus::default(), selections: selection::Selections::default(), grab: None, grabs: grab::Grabs::default(), time: 0 }
    }

    /// 新しい接続。接続の数が上限なら `None`。
    pub fn connect(&mut self) -> Option<Client> {
        let number = (1..=CLIENTS).find(|number| !self.clients.contains_key(&Client(*number)))?;
        self.clients.insert(Client(number), Connection { phase: Phase::Greeting, pending: Vec::new(), outgoing: Vec::new(), sequence: 0, held: false, leaving: false, long_requests: false, discarding: 0 });
        Some(Client(number))
    }

    /// 接続を閉じて、その接続の作った資源を捨てる。他の接続がサーバーを掴んでいる間は、放されるまで捨てない。
    ///
    /// 掴んでいる接続を閉じると待っていた要求を実行するので、扱わない要求があれば [`Unsupported`] を返す。
    pub fn disconnect(&mut self, client: Client) -> Result<(), Unsupported> {
        if self.grab.is_some_and(|grabber| grabber != client) {
            if let Some(connection) = self.clients.get_mut(&client) {
                connection.leaving = true;
            }
            return Ok(());
        }
        self.discard(client);
        self.resume()
    }

    /// 接続と、その接続の作った資源を捨てる。
    fn discard(&mut self, client: Client) {
        if !self.clients.contains_key(&client) {
            return;
        }
        // 閉じる接続の掴みは、資源を捨てる前に放す。
        self.release_grabs(client);
        self.clients.remove(&client);
        self.selections.drop_client(client);
        for colormap in self.resources.colormaps(client) {
            self.drop_colormap(colormap);
        }
        self.resources.forget(client);
        self.windows.forget(client);
        for id in self.windows.made_by(client) {
            self.destroy(id);
        }
        if self.grab == Some(client) {
            self.grab = None;
        }
    }

    /// 掴みが放されている間、待たせた接続の要求を実行し、閉じた接続の後始末をする。
    fn resume(&mut self) -> Result<(), Unsupported> {
        while self.grab.is_none() {
            let Some(client) = self.clients.iter().find(|(_, connection)| connection.held || connection.leaving).map(|(client, _)| *client) else { break };
            let Some(connection) = self.clients.get_mut(&client) else { break };
            let leaving = connection.leaving;
            connection.held = false;
            // 読めない接続の始めは、[`Server::serve`] が接続を捨てる。
            if let Ok(done) = self.serve(client) {
                done?;
            }
            // 掴み直されたなら、後始末は次に放されたとき。
            if leaving && self.grab.is_none_or(|grabber| grabber == client) {
                self.discard(client);
            }
        }
        Ok(())
    }

    /// `client` へ送るバイトを取り出す。
    pub fn take(&mut self, client: Client) -> Vec<u8> {
        self.clients.get_mut(&client).map(|connection| core::mem::take(&mut connection.outgoing)).absent_default(Absent::NotFound)
    }

    /// `client` から届いたバイトを受けて、そろった要求を順に実行する。
    ///
    /// 扱わない要求に当たると [`Unsupported`] を返し、それより後の要求は実行しない。
    pub fn receive(&mut self, client: Client, bytes: &[u8]) -> Result<Result<(), Unsupported>, Gone> {
        let connection = self.clients.get_mut(&client).ok_or(Gone)?;
        connection.pending.extend_from_slice(bytes);
        let done = self.serve(client)?;
        Ok(done.and_then(|()| self.resume()))
    }

    /// `client` の届いた要求を、そろった順に実行する。
    fn serve(&mut self, client: Client) -> Result<Result<(), Unsupported>, Gone> {
        loop {
            let held = self.grab.is_some_and(|grabber| grabber != client);
            let connection = self.clients.get_mut(&client).ok_or(Gone)?;
            if held {
                connection.held = true;
                return Ok(Ok(()));
            }
            match connection.phase {
                Phase::Greeting => match setup::read(&connection.pending) {
                    setup::Greeting::Partial => return Ok(Ok(())),
                    setup::Greeting::Unreadable => {
                        self.discard(client);
                        return Err(Gone);
                    }
                    setup::Greeting::Read { order, length } => {
                        connection.pending.drain(..length);
                        connection.phase = Phase::Open(order);
                        connection.outgoing.extend(setup::accept(order, client, self.screen));
                    }
                },
                Phase::Open(order) => {
                    let skipped = connection.discarding.min(connection.pending.len());
                    connection.pending.drain(..skipped);
                    connection.discarding = connection.discarding.saturating_sub(skipped);
                    let Some(&[opcode, data, first, second]) = connection.pending.first_chunk::<4>() else { return Ok(Ok(())) };
                    let units = order.u16([first, second]);
                    // 長さ 0 は、拡張を有効にした接続では、次の 4 バイトが長さ。
                    let long = units == 0 && connection.long_requests;
                    let (units, header) = if long {
                        let Some(&[_, _, _, _, a, b, c, d]) = connection.pending.first_chunk::<8>() else { return Ok(Ok(())) };
                        (order.u32([a, b, c, d]), 8_usize)
                    } else {
                        (u32::from(units), 4)
                    };
                    // 長さがヘッダより短ければ長さの誤りにして、ヘッダだけ捨てる。
                    let length = sake_num::host_len(units).saturating_mul(4).max(header);
                    let whole = sake_num::host_len(units).saturating_mul(4) >= header && units <= extension::LONGEST;
                    if whole && connection.pending.len() < length {
                        return Ok(Ok(()));
                    }
                    let taken = length.min(connection.pending.len());
                    let request: Vec<u8> = connection.pending.drain(..taken).collect();
                    connection.discarding = length.saturating_sub(taken);
                    connection.sequence = connection.sequence.wrapping_add(1);
                    let body = request.get(header..).absent(Absent::PastEnd, &[]);
                    let done = if whole { self.request(client, request::Head { opcode, data }, Fields::new(order, body)) } else { Err(Fail::Error(Code::Length, 0)) };
                    match done {
                        Ok(()) => {}
                        Err(Fail::Error(code, value)) => self.error(client, code, value, opcode),
                        Err(Fail::Unsupported(what)) => return Ok(Err(what)),
                    }
                }
            }
        }
    }

    /// 返事を送る。`data` は 2 バイト目、`fixed` は 8 バイト目から 32 バイト目まで、`extra` はその後ろ (4 の倍数)。
    fn reply(&mut self, client: Client, data: u8, body: impl FnOnce(Writer) -> Writer) {
        let Some(connection) = self.clients.get_mut(&client) else { return };
        let Phase::Open(order) = connection.phase else { return };
        let fields = body(Writer::new(order)).filled(24);
        let fields = fields.finish();
        let extra = fields.len().saturating_sub(24);
        let words = sake_num::len32(extra.saturating_add(pad(extra)) / 4);
        let Some(words) = words else { return };
        let reply = Writer::new(order).u8(1).u8(data).u16(connection.sequence).u32(words).raw(&fields).zeros(pad(extra));
        connection.outgoing.extend(reply.finish());
    }

    fn error(&mut self, client: Client, code: Code, value: u32, opcode: u8) {
        let Some(connection) = self.clients.get_mut(&client) else { return };
        let Phase::Open(order) = connection.phase else { return };
        let error = Writer::new(order).u8(0).u8(code.number()).u16(connection.sequence).u32(value).u16(0).u8(opcode).filled(32);
        connection.outgoing.extend(error.finish());
    }

    /// 出来事を `client` に送る。`body` は 5 バイト目から。
    fn event(&mut self, client: Client, code: u8, detail: u8, body: impl FnOnce(Writer) -> Writer) {
        let Some(connection) = self.clients.get_mut(&client) else { return };
        let Phase::Open(order) = connection.phase else { return };
        let event = body(Writer::new(order).u8(code).u8(detail).u16(connection.sequence)).filled(32);
        connection.outgoing.extend(event.finish());
    }

    /// `client` が新しく作る番号として `id` が使えることを確かめる。
    fn fresh(&self, client: Client, id: u32) -> Result<(), Fail> {
        let used = self.windows.get(WindowId(id)).is_some() || self.resources.used(id);
        if owner(id) != Some(client) || used { Err(Fail::Error(Code::IdChoice, id)) } else { Ok(()) }
    }

    fn window(&self, id: WindowId) -> Result<&Window, Fail> {
        self.windows.get(id).ok_or(Fail::Error(Code::Window, id.0))
    }
}

/// 番号を作った接続。サーバーの番号は `None`。
fn owner(id: u32) -> Option<Client> {
    let number = id >> RESOURCE_SHIFT;
    (number != 0).then_some(Client(number))
}

#[cfg(test)]
mod tests;
