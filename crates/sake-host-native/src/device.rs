//! 入力の相手。

use sake::host::Pending;
use sake_drive::device::Device;
use sake_drive::scenes::Scenes;

use crate::NativeHost;

impl NativeHost {
    /// ベンチの台本の駆動 ([`sake_drive::bench::Driver`]) を入力の機器にする。
    ///
    /// # 契約
    /// - 後: ゲストの書く `BENCH-WAIT` の行に答えてクリックを入力として返すホスト @test(the_bench_driver_clicks_through_a_wait_on_the_native_host)
    #[must_use]
    pub fn with_bench(mut self) -> NativeHost {
        self.device = Device::Bench(sake_drive::bench::Driver::default());
        self
    }

    /// 時刻を決めた入力の台本 ([`sake_trace::text::inputs`]) を入力の機器にする。
    ///
    /// # 契約
    /// - 後: `script` の入力をその時刻に届けるホスト @test(a_script_delivers_its_inputs_at_their_times)
    #[must_use]
    pub fn with_script(mut self, script: Pending) -> NativeHost {
        self.device = Device::Script(script);
        self
    }

    /// 体験版の場面の台本の駆動 ([`Scenes`]) を入力の機器にする。
    ///
    /// # 契約
    /// - 後: 見せた画面を `scenes` に渡し、その操作を入力として返し、台本が終われば止まるホスト @test(the_native_host_plays_a_program_until_it_ends)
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
        self.device.scenes()
    }
}
