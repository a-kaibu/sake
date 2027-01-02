//! `SendEvent`: クライアントの作った出来事を、他の接続に届ける。順と宛先は Xorg の `dix/events.c` に合わせる。

use sake_num::{Absent, OrAbsent as _};

use super::id::WindowId;
use super::window::{EventMask, mask};
use super::{Client, Code, Fail, Phase, Server, owner};
use sake_num::Endian;

use crate::wire::Fields;

/// 届ける先に、ポインタの下のウィンドウを指す番号。
const POINTER_WINDOW: u32 = 0;
/// 届ける先に、入力の焦点を指す番号。
const INPUT_FOCUS: u32 = 1;
/// `SendEvent` で送られた出来事の、種類の上の旗。
const SENT: u8 = 0x80;
/// `KeymapNotify` は要求の番号の欄を持たない。
const KEYMAP_NOTIFY: u8 = 11;
/// `ClientMessage`。2 バイト目が中身の幅 (8・16・32)。
const CLIENT_MESSAGE: u8 = 33;

/// 出来事の 4 バイトの欄と 2 バイトの欄の位置 (Xorg の `dix/swaprep.c`)。要求の番号の欄は含まない。
const fn layout(code: u8, format: u8) -> (&'static [usize], &'static [usize]) {
    match code {
        // キー、ボタン、ポインタの動きと EnterNotify・LeaveNotify。
        2..=8 => (&[4, 8, 12, 16], &[20, 22, 24, 26, 28]),
        // FocusIn・FocusOut と VisibilityNotify。
        9 | 10 | 15 => (&[4], &[]),
        // Expose。
        12 => (&[4], &[8, 10, 12, 14, 16]),
        // GraphicsExposure。
        13 => (&[4], &[8, 10, 12, 14, 16, 18]),
        // NoExposure。
        14 => (&[4], &[8]),
        // CreateNotify。
        16 => (&[4, 8], &[12, 14, 16, 18, 20]),
        // DestroyNotify・UnmapNotify・MapNotify・MapRequest と ColormapNotify。
        17..=20 | 32 => (&[4, 8], &[]),
        // ReparentNotify。
        21 => (&[4, 8, 12], &[16, 18]),
        // ConfigureNotify。
        22 => (&[4, 8, 12], &[16, 18, 20, 22, 24]),
        // ConfigureRequest。
        23 => (&[4, 8, 12], &[16, 18, 20, 22, 24, 26]),
        // GravityNotify。
        24 => (&[4, 8], &[12, 14]),
        // ResizeRequest。
        25 => (&[4], &[8, 10]),
        // CirculateNotify・CirculateRequest と PropertyNotify・SelectionClear。
        26..=29 => (&[4, 8, 12], &[]),
        // SelectionRequest。
        30 => (&[4, 8, 12, 16, 20, 24], &[]),
        // SelectionNotify。
        31 => (&[4, 8, 12, 16, 20], &[]),
        CLIENT_MESSAGE => match format {
            16 => (&[4, 8], &[12, 14, 16, 18, 20, 22, 24, 26, 28, 30]),
            32 => (&[4, 8, 12, 16, 20, 24, 28], &[]),
            _ => (&[4, 8], &[]),
        },
        // KeymapNotify はバイトの並びで、MappingNotify は番号の他に並びを持つ欄が無い。
        _ => (&[], &[]),
    }
}

/// 出来事の欄のバイトの並びを逆にする。
fn swapped(mut event: [u8; 32]) -> [u8; 32] {
    let [code, format, ..] = event;
    let (longs, shorts) = layout(code & !SENT, format);
    for &at in longs {
        if let Some(field) = event.get_mut(at..).and_then(<[u8]>::first_chunk_mut::<4>) {
            field.reverse();
        }
    }
    for &at in shorts {
        if let Some(field) = event.get_mut(at..).and_then(<[u8]>::first_chunk_mut::<2>) {
            field.reverse();
        }
    }
    event
}

impl Server {
    pub(super) fn send_event(&mut self, propagate: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let order = fields.order();
        let destination = fields.u32()?;
        let selected = fields.u32()?;
        let mut event: [u8; 32] = fields.array()?;
        fields.done()?;
        let [kind, format, ..] = event;
        let code = kind & !SENT;
        let value = |value: u32| Fail::Error(Code::Value, value);
        // 拡張は一つも無いので、中核の出来事だけ。
        if !(2..=34).contains(&code) {
            return Err(value(u32::from(code)));
        }
        if code == CLIENT_MESSAGE && ![8, 16, 32].contains(&format) {
            return Err(value(u32::from(format)));
        }
        if selected & !mask::ALL.0 != 0 {
            return Err(value(selected));
        }
        // 入力の焦点は PointerRoot のままなので、焦点に送る先もポインタの下のウィンドウになる。
        let window = if destination == POINTER_WINDOW || destination == INPUT_FOCUS {
            self.windows.at(self.pointer.at)
        } else {
            WindowId(destination)
        };
        self.window(window)?;
        if propagate > 1 {
            return Err(value(u32::from(propagate)));
        }
        if let Some(first) = event.first_mut() {
            *first = code | SENT;
        }
        self.pass_on((window, EventMask(selected), propagate == 1), (event, order));
        Ok(())
    }

    /// `window` で `mask` を選ぶ接続に `event` (`order` の並び) を送る。`mask` が空なら、ウィンドウを作った接続に送る。
    /// 受ける接続が無く `propagate` なら、伝えるのを止められていない出来事を親へ渡す。
    fn pass_on(&mut self, (window, mut mask, propagate): (WindowId, EventMask, bool), (event, order): ([u8; 32], Endian)) {
        for id in self.windows.lineage(window) {
            let takers: Vec<Client> = if mask == EventMask::default() {
                owner(id.0).into_iter().filter(|client| self.clients.contains_key(client)).collect()
            } else {
                self.listeners(id, mask)
            };
            for &client in &takers {
                self.forward(client, event, order);
            }
            if !propagate || !takers.is_empty() {
                return;
            }
            let blocked = self.windows.get(id).map(|window| window.do_not_propagate).absent_default(Absent::NotFound);
            mask = mask.without(blocked);
            if mask == EventMask::default() {
                return;
            }
        }
    }

    fn forward(&mut self, client: Client, mut event: [u8; 32], order: Endian) {
        let Some(connection) = self.clients.get_mut(&client) else { return };
        let Phase::Open(theirs) = connection.phase else { return };
        if theirs != order {
            event = swapped(event);
        }
        let [code, ..] = event;
        if code & !SENT != KEYMAP_NOTIFY
            && let Some(field) = event.get_mut(2..).and_then(<[u8]>::first_chunk_mut::<2>)
        {
            *field = theirs.arranged(connection.sequence.to_le_bytes());
        }
        connection.core_message(event);
    }
}
