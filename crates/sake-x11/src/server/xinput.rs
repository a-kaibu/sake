//! XInput2 の拡張の要求。

use super::{Client, Code, Connection, Fail, Phase, Server, Unsupported, WindowId, owner};
use crate::wire::Fields;

mod deliver;
pub(super) mod devices;
mod grab;
mod listing;
pub(super) mod events;
mod focus;
mod properties;
mod query;
mod select;

pub(super) use select::Mask as XiMask;

pub(super) use deliver::Switched;
pub(super) use select::Selections;

/// XInput の要求の番号 (Xvfb と同じ)。
pub(super) const XINPUT: u8 = 131;

/// サーバーの持つ XInput の版。
const VERSION: Version = Version { major: 2, minor: 4 };

/// 接続ごとの XInput の状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Peer {
    /// `XIQueryVersion` で決めた版。
    version: Option<Version>,
    /// 使うポインタが決まった (中核のポインタ)。
    picked: bool,
}

/// XInput の版。順は (大きい方, 小さい方)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Version {
    major: u16,
    minor: u16,
}

/// 一度目の後に違う版を頼めるようになった版。
const FLEXIBLE: Version = Version { major: 2, minor: 2 };

impl Version {
    /// 接続が前に `held` を頼んでいて `asked` を頼んだ時の、答える版と次に覚える版。前より古い版を 2.2 より前で頼むと `None`。
    ///
    /// # 契約
    /// - 後: 答えはサーバーの版以下 @test(xinput_queries_match_xvfb)
    fn agreed(held: Option<Version>, asked: Version) -> Option<(Version, Version)> {
        let offered = asked.min(VERSION);
        let Some(held) = held else { return Some((offered, offered)) };
        if offered >= FLEXIBLE && held >= FLEXIBLE {
            return Some((offered, offered.max(held)));
        }
        (offered >= held).then_some((held, held))
    }
}

impl Connection {
    /// 開いた接続のバイトの順。
    pub(super) const fn order(&self) -> Option<sake_num::Endian> {
        match self.phase {
            Phase::Open(order) => Some(order),
            Phase::Greeting => None,
        }
    }

    /// 中核の出来事か誤りを送る。Xorg は送る前に、その接続の使う鍵盤を決める (`XkbFilterEvents`)。
    pub(super) fn core_message(&mut self, bytes: impl IntoIterator<Item = u8>) {
        self.input.picked = true;
        self.outgoing.extend(bytes);
    }
}

impl Server {
    /// 中核の要求 `opcode` を実行した接続には、使うポインタが決まる (Xorg の `PickPointer` を呼ぶ要求)。
    pub(super) fn pick(&mut self, client: Client, opcode: u8) {
        if matches!(opcode, 25..=35 | 38 | 39 | 41..=44 | 96 | 100..=106 | 116..=119)
            && let Some(connection) = self.clients.get_mut(&client)
        {
            connection.input.picked = true;
        }
    }

    pub(super) fn xinput(&mut self, client: Client, minor: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        match minor {
            1 => self.extension_version(client, fields),
            2 => self.xi_list_input_devices(client, fields),
            3 => self.xi_open_device(client, fields),
            4 => listing::close_device(fields),
            40 => self.xi_query_pointer(client, fields),
            42 => self.xi_change_cursor(fields),
            45 => self.client_pointer(client, fields),
            46 => self.xi_select_events(client, fields),
            47 => self.xi_query_version(client, fields),
            48 => self.xi_query_device(client, fields),
            51 => self.xi_grab_device(client, fields),
            52 => self.xi_ungrab_device(client, fields),
            59 => self.xi_get_property(client, fields),
            _ => Err(Fail::Unsupported(Unsupported::Request(XINPUT))),
        }
    }

    /// XInput 1 の `GetExtensionVersion`。
    fn extension_version(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let length = usize::from(fields.u16()?);
        fields.skip(2)?;
        fields.skip(length)?;
        fields.end()?;
        self.reply(client, 1, |out| out.u16(VERSION.major).u16(VERSION.minor).u8(1));
        Ok(())
    }

    fn xi_query_version(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let asked = Version { major: fields.u16()?, minor: fields.u16()? };
        fields.done()?;
        if asked.major < 2 {
            return Err(Fail::Error(Code::Value, u32::from(asked.major)));
        }
        let held = self.clients.get(&client).and_then(|connection| connection.input.version);
        let (answer, kept) = Version::agreed(held, asked).ok_or(Fail::Error(Code::Value, u32::from(asked.major)))?;
        if let Some(connection) = self.clients.get_mut(&client) {
            connection.input.version = Some(kept);
        }
        self.reply(client, 47, |out| out.u16(answer.major).u16(answer.minor));
        Ok(())
    }

    /// カーソルの形は画面の木に出ないので、誤りを確かめるだけ。中核のポインタにだけ付けられる。
    fn xi_change_cursor(&self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let window = fields.u32()?;
        let cursor = fields.u32()?;
        let device = fields.u16()?;
        fields.skip(2)?;
        fields.done()?;
        if device != devices::POINTER {
            return Err(Fail::Error(Code::Device, u32::from(device)));
        }
        if window != 0 {
            self.window(WindowId(window))?;
        }
        if cursor != 0 && !self.resources.cursor(cursor) {
            return Err(Fail::Error(Code::Cursor, cursor));
        }
        Ok(())
    }

    fn client_pointer(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let window = fields.u32()?;
        fields.done()?;
        let asked = if window == 0 {
            Some(client)
        } else {
            // 資源の番号なら、ウィンドウでなくてもよい。サーバーの番号は受けない。
            let made = self.windows.get(WindowId(window)).is_some() || self.resources.used(window);
            Some(owner(window).filter(|_| made).ok_or(Fail::Error(Code::Window, window))?)
        };
        let picked = asked.and_then(|asked| self.clients.get(&asked)).is_some_and(|connection| connection.input.picked);
        self.reply(client, 45, |out| out.u8(u8::from(picked)).u8(0).u16(if picked { devices::POINTER } else { 0 }));
        Ok(())
    }
}
