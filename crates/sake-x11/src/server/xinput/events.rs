//! XInput2 の出来事 (GenericEvent) の組み立てと届け先。順と欄は Xorg の `eventconvert.c`・`enterleave.c` に合わせる。

use sake_geom::Point;
use sake_num::{Absent, Endian, OrAbsent as _};

use crate::server::{Client, Connection, ROOT, Server, WindowId};
use crate::wire::Writer;

/// `GenericEvent` の番号。
const GENERIC: u8 = 35;

/// 中核と XTEST の装置。
pub(in crate::server) const POINTER: u16 = 2;
pub(in crate::server) const KEYBOARD: u16 = 3;
pub(in crate::server) const XTEST_POINTER: u16 = 4;
pub(in crate::server) const XTEST_KEYBOARD: u16 = 5;

/// 出来事の種類 (`XI_*`)。
pub(in crate::server) const CHANGED: u16 = 1;
pub(in crate::server) const BUTTON_PRESS: u16 = 4;
pub(in crate::server) const BUTTON_RELEASE: u16 = 5;
pub(in crate::server) const MOTION: u16 = 6;
pub(in crate::server) const ENTER: u16 = 7;
pub(in crate::server) const LEAVE: u16 = 8;
pub(in crate::server) const FOCUS_IN: u16 = 9;
pub(in crate::server) const FOCUS_OUT: u16 = 10;

/// 中核の装置か。
pub(in crate::server) const fn is_master(device: u16) -> bool {
    device == POINTER || device == KEYBOARD
}

/// 16.16 の固定小数。
pub(super) const fn fixed(value: i32) -> u32 {
    i32::cast_unsigned(value.saturating_mul(1 << 16))
}

/// ボタン・キー・動きの出来事。
#[derive(Clone, Copy)]
pub(in crate::server) struct Record {
    pub(in crate::server) kind: u16,
    pub(in crate::server) device: u16,
    pub(in crate::server) source: u16,
    pub(in crate::server) detail: u8,
    pub(in crate::server) event: WindowId,
    pub(in crate::server) child: Option<WindowId>,
    /// 中核の出来事の修飾キーの旗。
    pub(in crate::server) state: u16,
    /// 出来事の起きた位置。
    pub(in crate::server) at: Point<i32>,
    /// 軸の値 (動きだけ)。
    pub(in crate::server) valuators: Option<Point<i32>>,
}

/// 出入りと焦点の出来事。
#[derive(Clone, Copy)]
pub(in crate::server) struct Notice {
    pub(in crate::server) kind: u16,
    pub(in crate::server) device: u16,
    pub(in crate::server) source: u16,
    pub(in crate::server) mode: u8,
    pub(in crate::server) detail: u8,
    pub(in crate::server) window: WindowId,
    pub(in crate::server) child: Option<WindowId>,
}

impl Server {
    /// `window` で、装置 `device` の出来事 `kind` を選んだ接続。
    pub(in crate::server) fn xi_listeners(&self, window: WindowId, device: u16, kind: u16) -> Vec<Client> {
        self.windows.get(window).map_or_else(Vec::new, |found| found.xinput.listeners(device, is_master(device), u32::from(kind)))
    }

    /// `client` に拡張の出来事を送る。`body` は 13 バイト目から。
    pub(super) fn generic(&mut self, client: Client, (kind, device): (u16, u16), body: impl FnOnce(Writer) -> Writer) {
        let time = self.time;
        let Some(connection) = self.clients.get_mut(&client) else { return };
        let Some(order) = connection.order() else { return };
        let rest = body(Writer::new(order)).finish();
        // 長さは 32 バイトを超える分の 4 バイト単位。始めの欄は 16 バイト。
        let units = sake_num::len32(rest.len().saturating_add(16).saturating_sub(32) / 4).absent(Absent::PastEnd, 0);
        let event = Writer::new(order).u8(GENERIC).u8(super::XINPUT).u16(connection.sequence).u32(units).u16(kind).u16(device).u32(time).raw(&rest);
        connection.core_message(event.finish());
    }

    /// `client` にボタン・キー・動きの出来事を送る。
    pub(in crate::server) fn xi_device(&mut self, client: Client, record: Record) {
        let origin = self.windows.origin(record.event);
        let buttons = self.pointer.down;
        self.generic(client, (record.kind, record.device), |out| {
            let mut out = out
                .u32(u32::from(record.detail))
                .u32(ROOT.0)
                .u32(record.event.0)
                .u32(WindowId::or_none(record.child))
                .u32(fixed(record.at.x))
                .u32(fixed(record.at.y))
                .u32(fixed(record.at.x.saturating_sub(origin.x)))
                .u32(fixed(record.at.y.saturating_sub(origin.y)))
                // ボタンの旗は 8 語、軸の旗は 2 語。
                .u16(8)
                .u16(2)
                .u16(record.source)
                .u16(0)
                .u32(0);
            out = modifiers(out, record.state);
            // 組の欄と、ボタンの旗。
            out = out.zeros(4).raw(&button_mask(buttons)).zeros(28);
            let mask: u8 = if record.valuators.is_some() { 3 } else { 0 };
            out = out.u8(mask).zeros(7);
            for value in record.valuators.into_iter().flat_map(|at| [at.x, at.y]) {
                out = out.u32(i32::cast_unsigned(value)).u32(0);
            }
            out
        });
    }

    /// `notice` の出入りか焦点の出来事を `client` に送る。
    pub(in crate::server) fn xi_notice(&mut self, client: Client, notice: Notice, state: u16) {
        let origin = self.windows.origin(notice.window);
        let at = self.pointer.at;
        let focused = self.focused(notice.window);
        // Xorg の出入り・焦点の出来事の順直し (`SXIEnterEvent`) は、後ろに続くボタンの旗を写さないので、順の違う相手には 0。
        let swapped = self.clients.get(&client).and_then(Connection::order) == Some(Endian::Big);
        let buttons = self.pointer.down.filter(|_| !swapped);
        self.generic(client, (notice.kind, notice.device), |out| {
            let out = out
                .u16(notice.source)
                .u8(notice.mode)
                .u8(notice.detail)
                .u32(ROOT.0)
                .u32(notice.window.0)
                .u32(WindowId::or_none(notice.child))
                .u32(fixed(at.x))
                .u32(fixed(at.y))
                .u32(fixed(at.x.saturating_sub(origin.x)))
                .u32(fixed(at.y.saturating_sub(origin.y)));
            // 焦点の出来事は焦点の欄を使わず、ボタンの旗は全て (8 語)、出入りは 1 語。
            let crossing = notice.kind == ENTER || notice.kind == LEAVE;
            let (focus, words) = if crossing { (u8::from(focused), 1_u16) } else { (0, 8) };
            let out = out.u8(1).u8(focus).u16(words);
            modifiers(out, state).zeros(4).raw(&button_mask(buttons)).zeros(usize::from(words.saturating_sub(1)).saturating_mul(4))
        });
    }
}

/// 修飾キーの 4 つの欄 (押し下げ・一度だけ・固定・合わせたもの)。
fn modifiers(out: Writer, state: u16) -> Writer {
    let held = u32::from(state & 0xFF);
    out.u32(held).u32(0).u32(0).u32(held)
}

/// ボタンの旗の始めの 4 バイト。番号 `n` のボタンは `n` 番目のビットで、ビットはバイトの並びのまま。
fn button_mask(down: Option<u8>) -> [u8; 4] {
    down.map_or([0; 4], |button| 1_u32.wrapping_shl(u32::from(button)).to_le_bytes())
}
