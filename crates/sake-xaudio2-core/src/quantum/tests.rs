//! 混ぜる周波数の丸めと、拍の時刻。

use super::{Elapsed, PassNumber, Quantum};
use crate::units::{Frames, Rate};

/// guest/xaudiogap.golden の submix の行と guest/xaudioend.golden の quantum の行 (Windows の GetVoiceDetails の周波数)。
#[test]
fn rates_match_windows() {
    let kept = |quantum: Quantum, rate| quantum.rate(Rate::new(rate).unwrap()).hertz();
    for (rate, windows) in [
        (1_000, 1_000), (1_001, 1_100), (8_000, 8_000), (11_025, 11_100), (12_345, 12_400), (16_000, 16_000),
        (22_050, 22_100), (22_051, 22_100), (22_100, 22_100), (24_000, 24_000), (32_000, 32_000), (37_800, 37_800),
        (44_056, 44_000), (44_100, 44_100), (44_101, 44_100), (44_149, 44_100), (44_150, 44_100), (47_952, 47_900),
        (48_000, 48_000), (88_200, 88_200), (96_000, 96_000), (176_400, 176_400), (192_000, 192_000), (199_999, 199_900),
        (200_000, 200_000),
    ] {
        assert_eq!(kept(Quantum::Hundredth, rate), windows);
    }
    for (rate, windows) in [(48_000, 48_000), (44_100, 43_875), (24_000, 24_000)] {
        assert_eq!(kept(Quantum::Thousand24, rate), windows);
    }
}

/// 拍の始まりは、その拍に着いたと数える初めの時。
#[test]
fn passes_start_where_they_are_reached() {
    for quantum in [Quantum::Hundredth, Quantum::Thousand24] {
        for pass in (0..100_000).step_by(7) {
            let start = quantum.starts(PassNumber(pass));
            assert_eq!(quantum.reached(start), PassNumber(pass));
            assert!(pass == 0 || quantum.reached(Elapsed(start.0 - 1)) == PassNumber(pass - 1));
        }
    }
    assert_eq!(Quantum::Hundredth.frames(Rate::DEFAULT), Frames(480));
    assert_eq!(Quantum::Thousand24.frames(Rate::DEFAULT), Frames(1024));
}
