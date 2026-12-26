//! WMI のオブジェクトの状態。答える機械の姿と関数は `sake-ole32` の `wmi`。

use sake_save::Save;
use super::com::Counted;

/// WMI のオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Thing {
    /// 場所を探す物。
    #[save(1)]
    Locator,
    /// root\cimv2 への接続。
    #[save(2)]
    Services,
    /// クラスのインスタンスの列挙。
    #[save(3)]
    Rows {
        /// クラス。
        #[save(1)]
        class: Class,
        /// 一つだけのインスタンスを渡したか。
        #[save(2)]
        passed: bool,
    },
    /// インスタンス。
    #[save(4)]
    Row(#[save(1)] Class),
}

/// WMI のオブジェクトの全て。
#[derive(Debug, Default, Save)]
pub struct Wmi {
    /// 区画の番地からオブジェクトへ。
    #[save(1)]
    pub things: Counted<Thing>,
    /// インスタンスを渡したことがあるか。
    #[save(2)]
    pub passed_any: bool,
}

impl Wmi {
    /// 参照の残るオブジェクトが無いか。
    ///
    /// # 契約
    /// - 後: 全てのオブジェクトを放してあれば真 @test(sake::guests wmimods::the_default_host_matches_windows)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.things.counted_none()
    }
}

/// インスタンスを一つ持つクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Class {
    /// Win32_VideoController。
    #[save(1)]
    VideoController,
    /// Win32_BaseBoard。
    #[save(2)]
    BaseBoard,
    /// Win32_BIOS。
    #[save(3)]
    Bios,
    /// Win32_OperatingSystem。
    #[save(4)]
    OperatingSystem,
    /// Win32_ComputerSystem。
    #[save(5)]
    ComputerSystem,
}
