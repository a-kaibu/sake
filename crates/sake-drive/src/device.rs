//! 台本で動かす入力の機器。ネイティブのホストと Node のホストは、画面・入力・停止をここへ渡す。

use kome::Instant;
use sake_host::{Border, Frame, InputEvent, Pending};

use crate::bench::Driver;
use crate::scenes::Scenes;

/// 入力の機器。
#[derive(Debug, Default)]
pub enum Device {
    /// 無い。
    #[default]
    Absent,
    /// ベンチの台本の駆動 (`--bench`)。
    Bench(Driver),
    /// 時刻を決めた入力の台本 (`--input`)。
    Script(Pending),
    /// 体験版の場面の台本の駆動。
    Scenes(Box<Scenes>),
}

impl Device {
    /// ベンチの台本の駆動。
    ///
    /// # 契約
    /// - 拒む: ベンチの駆動でなければ `None`
    /// - 後: ベンチの駆動 @test(a_device_without_a_script_gives_nothing) @test(a_script_device_gives_the_inputs_of_its_script)
    pub const fn bench(&mut self) -> Option<&mut Driver> {
        match self {
            Device::Bench(driver) => Some(driver),
            Device::Absent | Device::Script(_) | Device::Scenes(_) => None,
        }
    }

    /// 場面の台本の駆動。
    ///
    /// # 契約
    /// - 拒む: 入力の機器が場面の台本でなければ `None`
    /// - 後: 場面の台本の駆動 @test(a_device_without_a_script_gives_nothing)
    #[must_use]
    pub const fn scenes(&self) -> Option<&Scenes> {
        match self {
            Device::Scenes(scenes) => Some(scenes),
            Device::Absent | Device::Bench(_) | Device::Script(_) => None,
        }
    }

    /// 見せた画面。ベンチの駆動はクライアントの左上を、場面の台本の駆動は画面を受け取る。他の機器は画面を見ない (画面はゲストへ
    /// 何も返さないので、捨ててもゲストの振る舞いは変わらない)。
    ///
    /// # 契約
    /// - 後: ベンチと場面の台本の駆動に画面を伝え、他は捨てる @test(a_device_without_a_script_gives_nothing)
    pub fn frame(&mut self, frame: Frame) {
        match self {
            Device::Bench(driver) => driver.frame(&frame),
            Device::Scenes(scenes) => scenes.frame(frame),
            Device::Absent | Device::Script(_) => {}
        }
    }

    /// ウィンドウの枠。ベンチの駆動はクライアントの左上だけを要るので、枠を受け取るのは場面の台本の駆動だけ。
    ///
    /// # 契約
    /// - 後: 場面の台本の駆動に枠を伝え、他は捨てる @test(a_device_without_a_script_gives_nothing)
    pub fn border(&mut self, border: Border) {
        match self {
            Device::Scenes(scenes) => scenes.border(border),
            Device::Bench(_) | Device::Absent | Device::Script(_) => {}
        }
    }

    /// 時刻 `now` までに届く一番早い入力。
    ///
    /// # 契約
    /// - 拒む: 入力の機器が無いか、時刻 `now` までに届く入力が無ければ `None`
    /// - 後: 入力の機器の、時刻 `now` までに届く一番早い出来事 @test(a_script_device_gives_the_inputs_of_its_script) @test(a_device_without_a_script_gives_nothing)
    pub fn input(&mut self, now: Instant) -> Option<InputEvent> {
        match self {
            Device::Absent => None,
            Device::Bench(driver) => driver.input(now),
            Device::Script(script) => script.take(now),
            Device::Scenes(scenes) => scenes.input(now),
        }
    }

    /// 次の入力が届く時刻。
    ///
    /// # 契約
    /// - 拒む: 入力の機器が無いか、これから届く入力が無ければ `None`
    /// - 後: 入力の機器の次の出来事の時刻 @test(a_script_device_gives_the_inputs_of_its_script) @test(a_device_without_a_script_gives_nothing)
    #[must_use]
    pub fn next_input(&self) -> Option<Instant> {
        match self {
            Device::Absent => None,
            Device::Bench(driver) => driver.next_input(),
            Device::Script(script) => script.next_due(),
            Device::Scenes(scenes) => scenes.next_input(),
        }
    }

    /// 駆動が実行を止めるか: ベンチの駆動が台本の終わり (`BENCH-END`) を読んだか、場面の台本が終わった。
    ///
    /// # 契約
    /// - 後: ベンチか場面の台本が終わっていれば真、他の機器は偽 @test(a_device_without_a_script_gives_nothing)
    #[must_use]
    pub fn ended(&self) -> bool {
        match self {
            Device::Bench(driver) => driver.ended(),
            Device::Scenes(scenes) => scenes.ended(),
            Device::Absent | Device::Script(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn a_device_without_a_script_gives_nothing() {
        for mut device in [Device::Absent, Device::Script(Pending::default())] {
            assert!(device.bench().is_none() && device.scenes().is_none());
            assert_eq!((device.next_input(), device.input(Instant::from_nanos(u64::MAX)), device.ended()), (None, None, false));
        }
        let mut bench = Device::Bench(Driver::default());
        assert!(bench.bench().is_some() && bench.scenes().is_none() && !bench.ended());
    }

    proptest! {
        /// 台本の機器の入力は、時刻の順 (同じ時刻は書いた順) に、その時刻を過ぎてから届く。
        #[test]
        fn a_script_device_gives_the_inputs_of_its_script(mut inputs in proptest::collection::vec((0u64..50, 0i32..9), 0..12), asked in proptest::collection::vec(0u64..60, 0..24)) {
            let mut script = Pending::default();
            for &(at, x) in &inputs {
                script.add(Instant::from_nanos(at), InputEvent::Move { x, y: 0 });
            }
            let mut device = Device::Script(script);
            prop_assert!(device.bench().is_none());
            inputs.sort_by_key(|&(at, _)| at);
            let mut left = &inputs[..];
            for now in asked {
                prop_assert_eq!(device.next_input(), left.first().map(|&(at, _)| Instant::from_nanos(at)));
                let due = left.split_first().filter(|((at, _), _)| *at <= now);
                prop_assert_eq!(device.input(Instant::from_nanos(now)), due.map(|(&(_, x), _)| InputEvent::Move { x, y: 0 }));
                if let Some((_, rest)) = due {
                    left = rest;
                }
            }
        }
    }
}
