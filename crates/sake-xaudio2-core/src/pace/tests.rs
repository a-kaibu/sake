//! 拍の進み: Windows の GetState の並びと、どの声でも成り立つ性質。

use proptest::prelude::*;
use sake_save::{read, write};

use super::{Pace, Position, Walk};
use crate::quantum::Quantum;
use crate::units::{Rate, Ratio};

/// 途切れない声の、拍ごとに要る標本の数を足したもの。
fn played(walk: Walk, rate: u32, ratio: f32, out: u32, quantum: Quantum, passes: usize) -> Vec<u32> {
    let out = quantum.rate(Rate::new(out).unwrap());
    let pace = Pace::new(Rate::new(rate).unwrap(), Ratio::new(ratio).unwrap(), out, quantum.frames(out), walk);
    let (mut position, mut total) = (Position::START, 0u32);
    (0..passes)
        .map(|_| {
            let need = pace.need(position);
            position = pace.after(position, need);
            total = need.0.saturating_add(total);
            total
        })
        .collect()
}

/// guest/xaudiocb.golden の rate の場面と、guest/xaudioend.golden の quantum の場面 (Windows の GetState の SamplesPlayed)。
#[test]
fn frames_match_windows() {
    let scenes: [(Walk, u32, f32, [u32; 10]); 14] = [
        (Walk::Stereo16, 44_100, 1.0, [441, 882, 1323, 1764, 2205, 2646, 3087, 3528, 3969, 4410]),
        (Walk::Mono16, 22_050, 1.0, [221, 442, 662, 883, 1103, 1324, 1544, 1765, 1985, 2206]),
        (Walk::Single, 11_025, 1.0, [111, 221, 331, 442, 552, 662, 772, 883, 993, 1103]),
        (Walk::Single, 8_000, 1.0, [81, 161, 241, 321, 401, 481, 561, 641, 721, 801]),
        (Walk::Stereo16, 96_000, 1.0, [961, 1921, 2881, 3841, 4801, 5761, 6721, 7681, 8641, 9601]),
        (Walk::Stereo16, 44_100, 1.1, [486, 971, 1456, 1941, 2426, 2911, 3396, 3881, 4366, 4852]),
        (Walk::Stereo16, 44_100, 0.75, [331, 662, 993, 1323, 1654, 1985, 2316, 2646, 2977, 3308]),
        (Walk::Stereo16, 48_000, 0.333, [160, 320, 480, 640, 800, 960, 1119, 1279, 1439, 1599]),
        (Walk::Mono16, 48_000, 1.059_463_1, [509, 1018, 1526, 2035, 2543, 3052, 3560, 4069, 4577, 5086]),
        (Walk::Single, 44_100, 1.0, [441, 883, 1324, 1765, 2206, 2647, 3088, 3529, 3970, 4411]),
        (Walk::Single, 22_050, 1.3, [287, 574, 860, 1147, 1434, 1720, 2007, 2294, 2580, 2867]),
        (Walk::Mono16, 200_000, 1.0, [2000, 4000, 6000, 8000, 10000, 12000, 14000, 16000, 18000, 20000]),
        (Walk::Mono16, 1_000, 1.0, [11, 21, 31, 41, 51, 61, 71, 81, 91, 101]),
        (Walk::Mono16, 1_000, 1.0 / 1024.0, [1, 1, 1, 1, 1, 1, 1, 1, 1, 1]),
    ];
    for (walk, rate, ratio, windows) in scenes {
        assert_eq!(played(walk, rate, ratio, 48_000, Quantum::Hundredth, 10), windows, "{rate} Hz を {ratio} 倍");
    }
    for (walk, rate, out, windows) in [
        (Walk::Stereo16, 44_100, 48_000, [941, 1882, 2823]),
        (Walk::Single, 48_000, 48_000, [1024, 2048, 3072]),
        (Walk::Stereo16, 44_100, 44_100, [941, 1882, 2823]),
        (Walk::Single, 48_000, 44_100, [1025, 2049, 3073]),
        (Walk::Stereo16, 44_100, 24_000, [941, 1882, 2823]),
        (Walk::Single, 48_000, 24_000, [1025, 2049, 3073]),
    ] {
        assert_eq!(played(walk, rate, 1.0, out, Quantum::Thousand24, 3), windows, "{rate} Hz を {out} Hz へ");
    }
}

/// 任意の声の進み。
fn pace() -> impl Strategy<Value = Pace> {
    let walk = prop_oneof![Just(Walk::Single), Just(Walk::Mono16), Just(Walk::Stereo16)];
    let quantum = prop_oneof![Just(Quantum::Hundredth), Just(Quantum::Thousand24)];
    (walk, 1_000..=200_000u32, 1.0f32 / 1024.0..=1024.0, 1_000..=200_000u32, quantum).prop_map(|(walk, rate, ratio, out, quantum)| {
        let out = quantum.rate(Rate::new(out).unwrap());
        Pace::new(Rate::new(rate).unwrap(), Ratio::new(ratio).unwrap(), out, quantum.frames(out), walk)
    })
}

proptest! {
    /// 使った標本の数は、比の通りの位置から離れない。位置はいつも保存でき、読み戻せる。
    #[test]
    fn positions_follow_the_ratio(pace in pace(), passes in 1usize..20) {
        let (mut position, mut total) = (Position::START, 0.0);
        for pass in 1..=passes {
            let need = pace.need(position);
            position = pace.after(position, need);
            prop_assert_eq!(read::<Position>(&write(&position)), Ok(position));
            total += f64::from(need.0);
            let exact = f64::from(pace.step) * f64::from(pace.frames.0) * f64::from(u32::try_from(pass).unwrap());
            // 一標本ごとの丸めの幅は、足した数の大きさの 2^-24 倍まで。
            let drift = 2.0 + f64::from(pace.step) + exact / 1000.0;
            prop_assert!((total - exact).abs() <= drift, "{} 標本使い、比では {}", total, exact);
        }
    }

    /// 次の拍は、前の拍で要ると数えた標本の後ろへは戻らない。
    #[test]
    fn needs_never_go_back(pace in pace()) {
        let need = pace.need(Position::START);
        let after = pace.after(Position::START, need);
        prop_assert!((0.0..1.0).contains(&after.fraction) && after.lead >= -1);
    }
}
