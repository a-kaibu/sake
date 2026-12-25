//! 入力の相手。

use sake::host::Pending;
use sake::host::scenes::Scenes;

use crate::NativeHost;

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
    Scenes(Box<Scenes>),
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

impl NativeHost {
    /// ベンチの台本の駆動 ([`sake::host::bench::Driver`]) を入力の機器にする。
    ///
    /// # 契約
    /// - 後: ゲストの書く `BENCH-WAIT` の行に答えてクリックを入力として返すホスト @test(the_bench_driver_clicks_through_a_wait_on_the_native_host)
    /// - 変える: なし
    #[must_use]
    pub fn with_bench(mut self) -> NativeHost {
        self.device = Device::Bench(sake::host::bench::Driver::default());
        self
    }

    /// 時刻を決めた入力の台本 ([`sake::trace::text::inputs`]) を入力の機器にする。
    ///
    /// # 契約
    /// - 後: `script` の入力をその時刻に届けるホスト @test(a_script_delivers_its_inputs_at_their_times)
    /// - 変える: なし
    #[must_use]
    pub fn with_script(mut self, script: Pending) -> NativeHost {
        self.device = Device::Script(script);
        self
    }

    /// 体験版の場面の台本の駆動 ([`Scenes`]) を入力の機器にする。
    ///
    /// # 契約
    /// - 後: 見せた画面を `scenes` に渡し、その操作を入力として返し、台本が終われば止まるホスト @test(the_native_host_plays_a_program_until_it_ends)
    /// - 変える: なし
    #[must_use]
    pub fn with_scenes(mut self, scenes: Scenes) -> NativeHost {
        self.device = Device::Scenes(Box::new(scenes));
        self
    }

    /// 体験版の場面の台本の駆動。
    ///
    /// # 契約
    /// - 拒む: 入力の機器が場面の台本でなければ `None` @test(the_native_host_plays_a_program_until_it_ends)
    /// - 後: 場面の台本の駆動 @test(the_native_host_plays_a_program_until_it_ends)
    #[must_use]
    pub const fn scenes(&self) -> Option<&Scenes> {
        match &self.device {
            Device::Scenes(scenes) => Some(scenes),
            Device::Absent | Device::Bench(_) | Device::Script(_) => None,
        }
    }
}
