//! 作る関数が作るもの。

use kome::SignalMode;
use sake_winapi::error::WinError;

use crate::handles::rights::Kind;
use crate::wait::semaphore::{Counts, countable};

/// 作るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recipe {
    /// イベント。
    Event {
        /// 合図の戻り方。
        mode: SignalMode,
        /// 初めに立つか。
        set: bool,
    },
    /// セマフォ。
    Semaphore {
        /// 始めの数。
        first: u32,
        /// 最大の数。
        most: u32,
    },
    /// mutex。
    Mutex {
        /// 呼んだスレッドが持つか。
        held: bool,
    },
    /// 待機可能タイマ。
    Timer {
        /// 合図の戻り方。
        mode: SignalMode,
        /// 期限そのものに合わせるか (CREATE_WAITABLE_TIMER_HIGH_RESOLUTION)。
        fine: bool,
    },
}

impl Recipe {
    /// 作るものの種類。
    #[must_use]
    pub const fn kind(self) -> Kind {
        match self {
            Recipe::Event { .. } => Kind::Event,
            Recipe::Semaphore { .. } => Kind::Semaphore,
            Recipe::Mutex { .. } => Kind::Mutex,
            Recipe::Timer { .. } => Kind::Timer,
        }
    }

    pub(super) const fn makeable(self) -> Result<(), WinError> {
        match self {
            Recipe::Semaphore { first, most } => {
                if countable(Counts { first, most }) { Ok(()) } else { Err(WinError::INVALID_PARAMETER) }
            }
            Recipe::Event { .. } | Recipe::Mutex { .. } | Recipe::Timer { .. } => Ok(()),
        }
    }
}

/// イベントとタイマの合図の戻り方。
#[must_use]
pub const fn mode(manual: bool) -> SignalMode {
    if manual { SignalMode::Keep } else { SignalMode::Consume }
}
