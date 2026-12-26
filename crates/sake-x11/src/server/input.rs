//! ポインタとボタン。

use sake_num::{Absent, OrAbsent as _};
use sake_geom::Point;
use sake_geom::Size;

use super::window::mask;
use super::{ROOT, Server, Unsupported};

/// 押している最初のボタン (左) の状態の旗。
const BUTTON1: u16 = 0x100;

#[derive(Clone, Copy, Debug)]
pub(super) struct Pointer {
    pub(super) at: Point<i32>,
    /// 画面に送った最後の時刻からの、接続の中の位置。
    pub(super) within: u32,
}

impl Pointer {
    /// Xorg は画面の中央から始める。
    pub(super) fn centre(screen: Size<u16>) -> Pointer {
        Pointer { at: Point { x: i32::from(screen.width / 2), y: i32::from(screen.height / 2) }, within: ROOT }
    }
}

impl Server {
    /// ポインタを `at` に動かして、左のボタンを押して離す。`time` は出来事の時刻 (ミリ秒)。
    ///
    /// ポインタの移動を受けると選んだウィンドウが通り道にあれば、出来事を起こせないので [`Unsupported`] で止め、何も送らない。
    pub fn click(&mut self, at: Point<i32>, time: u32) -> Result<(), Unsupported> {
        let target = self.windows.at(at);
        let crossed: Vec<u32> = self.windows.lineage(target).into_iter().chain(self.windows.lineage(self.pointer.within)).collect();
        let moved = at != self.pointer.at;
        if moved && crossed.iter().any(|id| self.windows.get(*id).is_some_and(|window| window.selects(mask::ENTER | mask::LEAVE | mask::MOTION))) {
            return Err(Unsupported::Event(7));
        }
        self.time = time;
        self.pointer = Pointer { at, within: target };
        let Some((event, child)) = self.receiver(target, mask::BUTTON_PRESS) else { return Ok(()) };
        let grabbed = self.windows.get(event).map(|window| window.listeners(mask::BUTTON_PRESS)).absent_default(Absent::NotFound);
        for client in grabbed {
            self.button(client, 4, Delivery { event, child, state: 0 });
            // 押している間は、押した接続が押したウィンドウを掴む。離したことは、その接続が選んでいれば送る。
            if self.windows.get(event).is_some_and(|window| window.selected.get(&client).is_some_and(|selected| selected & mask::BUTTON_RELEASE != 0)) {
                self.button(client, 5, Delivery { event, child, state: BUTTON1 });
            }
        }
        Ok(())
    }

    /// `source` から上へ、`events` を選んだ最初のウィンドウと、そこから `source` への道の子。
    fn receiver(&self, source: u32, events: u32) -> Option<(u32, u32)> {
        let mut child = 0;
        for id in self.windows.lineage(source) {
            let window = self.windows.get(id)?;
            if window.selects(events) {
                return Some((id, child));
            }
            if window.do_not_propagate & events != 0 {
                return None;
            }
            child = id;
        }
        None
    }

    fn button(&mut self, client: super::Client, code: u8, delivery: Delivery) {
        let at = self.pointer.at;
        let origin = self.windows.origin(delivery.event);
        let time = self.time;
        self.event(client, code, 1, |out| {
            out.u32(time)
                .u32(ROOT)
                .u32(delivery.event)
                .u32(delivery.child)
                .i16(at.x)
                .i16(at.y)
                .i16(at.x.saturating_sub(origin.x))
                .i16(at.y.saturating_sub(origin.y))
                .u16(delivery.state)
                .u8(1)
        });
    }
}

/// ボタンの出来事の届け先。
#[derive(Clone, Copy)]
struct Delivery {
    event: u32,
    child: u32,
    state: u16,
}
