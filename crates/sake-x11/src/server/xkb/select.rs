//! `XkbUseExtension`・`XkbSelectEvents`・`XkbPerClientFlags` と、接続ごとに覚えること。

use super::*;

/// `XkbPerClientFlags` の旗の全て。
const PER_CLIENT_FLAGS: u32 = 0x1F;
/// 操作の自動の戻しの旗。
const AUTO_RESET: u32 = 1 << 2;
/// 真偽の操作の全て。
const BOOLEAN_CONTROLS: u32 = 0x1FFF;
/// `MapNotify` の番号。選び方が他の出来事と違う。
const MAP_NOTIFY: u16 = 1 << 1;
/// 出来事の番号順の、詳しい選びの (バイト数, 知っている旗)。
const DETAILS: [(usize, u32); 12] = [
    (2, 0x7),
    (0, 0),
    (2, 0x3FFF),
    (4, 0xF800_1FFF),
    (4, 0xFFFF_FFFF),
    (4, 0xFFFF_FFFF),
    (2, 0x3FFF),
    (1, 0x3),
    (1, 0x1),
    (1, 0x1),
    (2, 0x7F),
    (2, 0x801F),
];
/// `StateNotify` の番号。
const STATE_NOTIFY: usize = 2;

/// 接続ごとの XKB の状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::server) struct Peer {
    /// `XkbUseExtension` を受けた。
    pub(in crate::server) initialized: bool,
    /// `XkbPerClientFlags` の旗。
    flags: u32,
    /// 操作の自動の戻し (戻す操作, 戻す値)。
    auto_controls: (u32, u32),
    /// 選んだ `StateNotify` の変化の旗。
    pub(super) state_details: u16,
}

impl Server {
    pub(super) fn xkb_use_extension(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let major = fields.u16()?;
        let minor = fields.u16()?;
        fields.done()?;
        // 試作版の 0.65 は 1.0 と同じに扱う。
        let supported = major == 1 || (major == 0 && minor == 65);
        if supported && let Some(connection) = self.clients.get_mut(&client) {
            connection.xkb.initialized = true;
        }
        self.reply(client, u8::from(supported), |out| out.u16(1).u16(0));
        Ok(())
    }

    pub(super) fn xkb_select_events(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let spec = fields.u16()?;
        let affect = fields.u16()?;
        let clear = fields.u16()?;
        let all = fields.u16()?;
        fields.u16()?;
        fields.u16()?;
        super::keyboard(spec).or_else(|fail| if super::POINTERS.contains(&spec) { Ok(0) } else { Err(fail) })?;
        let mut state = self.clients.get(&client).map_or_else(Peer::default, |connection| connection.xkb).state_details;
        for (number, &(size, known)) in DETAILS.iter().enumerate() {
            let bit = 1_u16.wrapping_shl(sake_num::Clamped::clamped(number));
            if bit == MAP_NOTIFY || affect & bit == 0 {
                continue;
            }
            let chosen = if clear & bit != 0 {
                0
            } else if all & bit != 0 {
                known
            } else {
                let (changed, values) = details(fields, size)?;
                let reason = sake_num::Clamped::clamped(number);
                matching(reason, changed, values)?;
                legal(reason, changed, known)?;
                let old = if number == STATE_NOTIFY { u32::from(state) } else { 0 };
                (old & !changed) | (changed & values)
            };
            if number == STATE_NOTIFY {
                let [low, high, ..] = chosen.to_le_bytes();
                state = u16::from_le_bytes([low, high]);
            }
        }
        let unknown = affect & !0x0FFF;
        if unknown != 0 {
            return Err(Fail::Error(Code::Value, value(33, u32::from(unknown.isolate_lowest_one()))));
        }
        fields.end()?;
        if let Some(connection) = self.clients.get_mut(&client) {
            connection.xkb.state_details = state;
        }
        Ok(())
    }

    pub(super) fn xkb_per_client_flags(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let spec = fields.u16()?;
        fields.skip(2)?;
        let change = fields.u32()?;
        let chosen = fields.u32()?;
        let controls = fields.u32()?;
        let automatic = fields.u32()?;
        let values = fields.u32()?;
        fields.done()?;
        keyboard(spec)?;
        legal(1, change, PER_CLIENT_FLAGS)?;
        matching(2, change, chosen)?;
        let Some(connection) = self.clients.get_mut(&client) else { return Ok(()) };
        let mut peer = connection.xkb;
        peer.flags = (peer.flags & !change) | chosen;
        if change & AUTO_RESET != 0 {
            if chosen & AUTO_RESET == 0 {
                peer.auto_controls = (0, 0);
            } else {
                legal(3, controls, BOOLEAN_CONTROLS)?;
                matching(4, controls, automatic)?;
                matching(5, automatic, values)?;
                let (kept, set) = peer.auto_controls;
                peer.auto_controls = ((kept & !controls) | (automatic & controls), (set & !controls) | (values & controls));
            }
        }
        connection.xkb = peer;
        let (automatic, values) = peer.auto_controls;
        self.reply(client, 0, |out| out.u32(PER_CLIENT_FLAGS).u32(peer.flags).u32(automatic).u32(values));
        Ok(())
    }
}

/// `size` バイトの (変える旗, 値)。1 バイトのものは 2 バイトの詰め物が続く。
fn details(fields: &mut Fields<'_>, size: usize) -> Result<(u32, u32), Fail> {
    Ok(match size {
        4 => (fields.u32()?, fields.u32()?),
        2 => (u32::from(fields.u16()?), u32::from(fields.u16()?)),
        _ => {
            let pair = (u32::from(fields.u8()?), u32::from(fields.u8()?));
            fields.skip(2)?;
            pair
        }
    })
}
