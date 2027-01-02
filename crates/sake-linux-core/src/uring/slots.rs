//! 登録した記述子の表の枠を名指す指定と、置いた結果。

use crate::errno::Errno;

/// `close` の閉じるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    /// 記述子。
    Descriptor(i32),
    /// 登録した表の枠。
    Slot(u32),
}

/// 開くものを置く枠の指定 (`file_index`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    /// この枠に置く。
    Slot(u32),
    /// 空いた枠を選ぶ (`IORING_FILE_INDEX_ALLOC`)。
    Free,
}

impl Destination {
    /// `file_index` の指定。0 は枠でなく記述子に開く。
    #[must_use]
    pub const fn named(file_index: u32) -> Option<Destination> {
        match file_index {
            0 => None,
            u32::MAX => Some(Destination::Free),
            beyond => Some(Destination::Slot(beyond.saturating_sub(1))),
        }
    }

    /// 表を登録していない輪で置こうとした失敗。空きを選ぶなら ENFILE、枠を名指すなら ENXIO。
    #[must_use]
    pub const fn without_table(self) -> Errno {
        match self {
            Destination::Slot(_) => Errno::NothingThere,
            Destination::Free => Errno::TooManyInSystem,
        }
    }
}

/// 枠に置いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Installed {
    /// 要求の答え。選んだ枠なら番号、名指した枠なら 0。
    pub answer: u32,
    /// 枠が前に持っていたもの。
    pub previous: Option<u64>,
}
