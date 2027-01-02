//! XKB (XKEYBOARD 1.0) の拡張の要求。表は [`crate::keyboard::xkb`]。表を変える要求は持たないので、名前を付けて止まる。

use super::{Client, Code, Fail, Server, Unsupported};
use crate::wire::Fields;

mod compat;
mod device;
mod map;
mod names;
mod select;
pub(super) mod state;

pub(super) use select::Peer;

/// XKB の要求の番号 (Xvfb と同じ)。
pub(super) const XKEYBOARD: u8 = 135;
/// XKB の出来事の番号。
pub(super) const EVENT: u8 = 85;

/// 中核のキーボードの装置の番号。
pub(super) const MASTER_KEYBOARD: u8 = 3;
/// `XkbUseCoreKbd` と `XkbDfltXIId`。
const CORE_KEYBOARD: u16 = 0x0100;
const DEFAULT_DEVICE: u16 = 0x0400;
/// キーボードの装置の番号 (中核・XTEST・Xvfb のキーボード)。
const KEYBOARDS: [u16; 3] = [3, 5, 7];
/// ポインタの装置 (中核・XTEST・Xvfb のマウス) と `XkbUseCorePtr`。
const POINTERS: [u16; 4] = [2, 4, 6, 0x0200];

/// `XkbGetDeviceInfo` の誤りの理由。装置が無い・キーボードでない。
const BAD_DEVICE: u32 = 0xFF;
const BAD_CLASS: u32 = 0xFE;

/// XKB の誤りの値。上の 8 ビットが理由。
const fn value(reason: u32, rest: u32) -> u32 {
    reason.wrapping_shl(24) | (rest & 0x00FF_FFFF)
}

/// 知らない旗があれば `BadValue`。
const fn legal(reason: u32, mask: u32, known: u32) -> Result<(), Fail> {
    if mask & !known != 0 { Err(Fail::Error(Code::Value, value(reason, mask & !known))) } else { Ok(()) }
}

/// `affect` に無い旗を `chosen` が持てば `BadMatch`。
const fn matching(reason: u32, affect: u32, chosen: u32) -> Result<(), Fail> {
    if chosen & !affect != 0 { Err(Fail::Error(Code::Match, value(reason, chosen & !affect))) } else { Ok(()) }
}

/// キーボードを指す装置の指定から、装置の番号。
fn keyboard(spec: u16) -> Result<u8, Fail> {
    let chosen = if spec == CORE_KEYBOARD || spec == DEFAULT_DEVICE { u16::from(MASTER_KEYBOARD) } else { spec };
    if KEYBOARDS.contains(&chosen) {
        let [low, _] = chosen.to_le_bytes();
        return Ok(low);
    }
    // 装置はあるがキーボードでなければ `BadKeyboard`、装置が無ければ XInput の `BadDevice`。
    let (code, reason) = if POINTERS.contains(&chosen) { (Code::Keyboard, BAD_CLASS) } else { (Code::Device, BAD_DEVICE) };
    Err(Fail::Error(code, value(reason, u32::from(spec))))
}

impl Server {
    pub(super) fn xkb(&mut self, client: Client, minor: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        if minor == 0 {
            return self.xkb_use_extension(client, fields);
        }
        if !self.clients.get(&client).is_some_and(|connection| connection.xkb.initialized) {
            return Err(Fail::Error(Code::Access, 0));
        }
        match minor {
            1 => self.xkb_select_events(client, fields),
            4 => self.xkb_get_state(client, fields),
            6 => self.xkb_get_controls(client, fields),
            8 => self.xkb_get_map(client, fields),
            10 => self.xkb_get_compat_map(client, fields),
            12 => self.xkb_get_indicator_state(client, fields),
            13 => self.xkb_get_indicator_map(client, fields),
            17 => self.xkb_get_names(client, fields),
            21 => self.xkb_per_client_flags(client, fields),
            24 => self.xkb_get_device_info(client, fields),
            _ => Err(Fail::Unsupported(Unsupported::Request(XKEYBOARD))),
        }
    }
}
