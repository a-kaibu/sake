//! サーバー: 接続、資源、要求の実行。
//!
//! 一つの接続には、まず接続の始め ([`setup`](self::setup))、続けて要求の列が届く。届いた切れ目はどこでもよい。
//! 返事・誤り・出来事は接続ごとに溜まり、[`Server::take`] で取り出す。

use sake_num::{Absent, OrAbsent as _};
mod draw;
mod id;
mod input;
mod property;
mod request;
mod scene;
mod setup;
mod window;

use sake_geom::Size;
use sake_ordered::BTreeMap as Map;

use self::id::{ContextId, FontId, WindowId};
use self::window::{Window, Windows};
use crate::atom::Atoms;
use crate::wire::{Fields, Order, Short, Writer, pad};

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

/// X の誤り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Code {
    Request,
    Value,
    Window,
    Pixmap,
    Atom,
    Cursor,
    Font,
    Match,
    Drawable,
    Access,
    Colormap,
    GContext,
    IdChoice,
    Name,
    Length,
}

impl Code {
    const fn number(self) -> u8 {
        match self {
            Code::Request => 1,
            Code::Value => 2,
            Code::Window => 3,
            Code::Pixmap => 4,
            Code::Atom => 5,
            Code::Cursor => 6,
            Code::Font => 7,
            Code::Match => 8,
            Code::Drawable => 9,
            Code::Access => 10,
            Code::Colormap => 12,
            Code::GContext => 13,
            Code::IdChoice => 14,
            Code::Name => 15,
            Code::Length => 16,
        }
    }
}

/// 要求を実行できない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fail {
    /// 誤りを返して次の要求へ進む。値は誤りの欄に書く数。
    Error(Code, u32),
    /// 扱わない。
    Unsupported(Unsupported),
}

impl From<Short> for Fail {
    fn from(Short: Short) -> Fail {
        Fail::Error(Code::Length, 0)
    }
}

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
}

/// 開いた字形。扱うのは `fixed` (6x13) だけなので、番号のほかに持つものは無い。
#[derive(Clone, Copy, Debug)]
struct Font;

/// 描画の状態 (GC)。
#[derive(Clone, Copy, Debug)]
struct Context {
    /// `ImageText8`・`PolyText8` の字形。
    font: Option<FontId>,
}

/// X サーバー。
#[derive(Debug)]
pub struct Server {
    screen: Size<u16>,
    atoms: Atoms,
    clients: Map<Client, Connection>,
    windows: Windows,
    fonts: Map<FontId, Font>,
    contexts: Map<ContextId, Context>,
    pointer: input::Pointer,
    /// 出来事の時刻 (ミリ秒)。
    time: u32,
}

impl Server {
    /// 画面の大きさ `screen` のサーバー。
    #[must_use]
    pub fn new(screen: Size<u16>) -> Server {
        Server { screen, atoms: Atoms::new(), clients: Map::new(), windows: Windows::new(screen), fonts: Map::new(), contexts: Map::new(), pointer: input::Pointer::centre(screen), time: 0 }
    }

    /// 新しい接続。接続の数が上限なら `None`。
    pub fn connect(&mut self) -> Option<Client> {
        let number = (1..=CLIENTS).find(|number| !self.clients.contains_key(&Client(*number)))?;
        self.clients.insert(Client(number), Connection { phase: Phase::Greeting, pending: Vec::new(), outgoing: Vec::new(), sequence: 0 });
        Some(Client(number))
    }

    /// 接続を閉じて、その接続の作った資源を捨てる。
    pub fn disconnect(&mut self, client: Client) {
        if self.clients.remove(&client).is_none() {
            return;
        }
        self.fonts.retain(|id, _| owner(id.0) != Some(client));
        self.contexts.retain(|id, _| owner(id.0) != Some(client));
        self.windows.forget(client);
        for id in self.windows.made_by(client) {
            self.destroy(id);
        }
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
        loop {
            let connection = self.clients.get_mut(&client).ok_or(Gone)?;
            match connection.phase {
                Phase::Greeting => match setup::read(&connection.pending) {
                    setup::Greeting::Partial => return Ok(Ok(())),
                    setup::Greeting::Unreadable => {
                        self.disconnect(client);
                        return Err(Gone);
                    }
                    setup::Greeting::Read { order, length } => {
                        connection.pending.drain(..length);
                        connection.phase = Phase::Open(order);
                        connection.outgoing.extend(setup::accept(order, client, self.screen));
                    }
                },
                Phase::Open(order) => {
                    let Some(&[opcode, data, first, second]) = connection.pending.first_chunk::<4>() else { return Ok(Ok(())) };
                    let units = order.u16([first, second]);
                    // (長さ 0 は BIG-REQUESTS の形。拡張を持たないので、長さの誤りにして 4 バイトだけ捨てる)
                    let length = usize::from(units.max(1)).saturating_mul(4);
                    if connection.pending.len() < length {
                        return Ok(Ok(()));
                    }
                    let request: Vec<u8> = connection.pending.drain(..length).collect();
                    connection.sequence = connection.sequence.wrapping_add(1);
                    let body = request.get(4..).absent(Absent::PastEnd, &[]);
                    let done = if units == 0 { Err(Fail::Error(Code::Length, 0)) } else { self.request(client, request::Head { opcode, data }, Fields::new(order, body)) };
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
        let used = self.windows.get(WindowId(id)).is_some() || self.fonts.contains_key(&FontId(id)) || self.contexts.contains_key(&ContextId(id));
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
