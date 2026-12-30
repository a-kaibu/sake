//! スレッドを待たせる錠: IDXGIKeyedMutex と ID3D10Multithread の Enter・Leave。
//!
//! 実機 (guest/d3d11keyed.golden・d3d11keyedbind.golden・d3d10mt.golden、CI の Windows): 共有の資源の錠の持ち主は資源の物一つ
//! (開き直した物は別)。返すと資源は全ての口から外れる。Enter・Leave は守りの旗によらず装置の再帰する錠を取り、放す。待つスレッドは
//! kome の合図で止め、放すスレッドが錠を渡して起こす。

use kome::{ObjectId, ThreadId};
use sake_ordered::BTreeMap;
use sake_winapi::step::{Answer, Ask, Halt, Step};
use sake_winapi::wait::Woken;

use super::{Acquiring, Entering, Kind};
use crate::lives::{Id, Objects};
use crate::sharing::Mutex;

mod gate;
mod keyed;
pub use gate::{Enter, Entrance, Leave};
pub use keyed::{AcquireSync, Keyed, ReleaseSync};
#[cfg(test)]
mod tests;

/// 錠の方法の、オブジェクトの表と錠と待つスレッドと呼んだスレッド。
pub struct Locking<'a> {
    /// オブジェクトの表。
    pub objects: &'a mut Objects<Kind>,
    /// 状態から外れた物を捨てる文脈。
    pub discarded: &'a mut Option<Id>,
    /// 共有の資源の錠。
    pub mutexes: &'a mut BTreeMap<Id, Mutex<Id, ThreadId>>,
    /// 共有の資源の錠を待つスレッド。
    pub acquiring: &'a mut BTreeMap<ThreadId, Acquiring>,
    /// 装置の錠を待つスレッド。
    pub entering: &'a mut BTreeMap<ThreadId, Entering>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// 合図とスレッドの待ちと内の参照の持ち主への頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    /// 一度で下りる合図を作る。
    Create,
    /// 合図 `signal` を `millis` ミリ秒まで待つ (INFINITE は期限なし)。
    Park {
        /// 合図。
        signal: ObjectId,
        /// 待つ時間。
        millis: u32,
    },
    /// 合図を立てる。
    Set(ObjectId),
    /// 合図を消す。
    Release(ObjectId),
    /// 状態から外れた物の内の参照を手放す。
    Drop(Vec<Id>),
}

/// [`Hold`] の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// 作った合図。
    Made(ObjectId),
    /// 待ちの解け方。
    Woken(Woken),
    /// 済んだ。
    Done,
}

impl Ask for Hold {
    type Reply = Held;
}

/// 一歩。
type Stepped<N> = Result<Step<Hold, N>, Halt>;

/// 値 `value` の答えで終える。
const fn done<N>(value: u32) -> Stepped<N> {
    Ok(Step::Done(Answer::new(value)))
}
