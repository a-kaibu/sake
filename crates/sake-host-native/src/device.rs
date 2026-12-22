//! 入力の相手。

use sake::host::Pending;

use crate::scenes::Scenes;

/// 入力の機器。
#[derive(Debug)]
pub(crate) enum Device {
    /// 無い。
    Absent,
    /// ベンチの台本の駆動 (`sake run --bench`)。
    Bench(sake::host::bench::Driver),
    /// 時刻を決めた入力の台本 (`sake prof run --input`)。
    Script(Pending),
    /// 体験版の場面の台本の駆動 (`sake prof run --scenes`)。
    Scenes(Scenes),
}

impl Device {
    /// ベンチの台本の駆動。
    ///
    /// # 契約
    /// - 拒む: ベンチの駆動でなければ `None`
    /// - 後: ベンチの駆動 @test(the_bench_driver_clicks_through_a_wait_on_the_native_host)
    /// - 変える: self
    pub(crate) const fn bench(&mut self) -> Option<&mut sake::host::bench::Driver> {
        match self {
            Device::Bench(driver) => Some(driver),
            Device::Absent | Device::Script(_) | Device::Scenes(_) => None,
        }
    }
}
