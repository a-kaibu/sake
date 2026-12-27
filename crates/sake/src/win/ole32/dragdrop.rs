//! ドラッグして落とす先の登録の、COM の側の記録 (`RegisterDragDrop`)。ウィンドウの側の記録は user32 のプロパティにある。
//!
//! Windows 実機 (guest/dragdrop.golden): 登録はアパートメントに結び付き、スレッドの COM が終わると先を Release して切り離す。
//! 切り離した登録はウィンドウに残る。

use kome::ThreadId;
use sake_ordered::BTreeMap;
use sake_save::Save;

/// 一つの登録。
#[derive(Clone, Copy, Debug, Save)]
struct Held {
    /// 登録したスレッド。
    #[save(1)]
    thread: ThreadId,
    /// 先のオブジェクト。
    #[save(2)]
    target: u32,
}

/// 生きている登録。
#[derive(Debug, Default, Save)]
pub struct Endpoints {
    /// プロセスで OleInitialize を呼んだことがある。
    #[save(1)]
    pub used: bool,
    /// 先をマーシャリングしたことがある。
    #[save(4)]
    pub marshaled: bool,
    /// マーシャリングの後で COM を終えたことがある (その後の最後の CoUninitialize は最後のエラーを 0 にする)。
    #[save(5)]
    pub ended: bool,
    /// 最後に振った番号。
    #[save(2)]
    last: u32,
    /// 番号ごとの登録。
    #[save(3)]
    held: BTreeMap<u32, Held>,
}

impl Endpoints {
    /// `thread` の先 `target` の登録を足し、その番号 (0 でない) を返す。
    pub fn open(&mut self, thread: ThreadId, target: u32) -> u32 {
        self.last = self.last.wrapping_add(1).max(1);
        self.held.insert(self.last, Held { thread, target });
        self.last
    }

    /// 番号 `serial` の登録を外して先を返す。切り離した後なら `None`。
    pub fn close(&mut self, serial: u32) -> Option<u32> {
        self.held.remove(&serial).map(|held| held.target)
    }

    /// `thread` の登録を全て外し、先を登録の順に返す。
    pub fn disconnect(&mut self, thread: ThreadId) -> Vec<u32> {
        let mut serials = Vec::new();
        for (&serial, held) in &self.held {
            if held.thread == thread {
                serials.push(serial);
            }
        }
        let mut targets = Vec::new();
        for serial in serials {
            if let Some(target) = self.close(serial) {
                targets.push(target);
            }
        }
        targets
    }
}
