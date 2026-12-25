//! 画面へ出す鎖の説明の検査。呼び出しとメモリの転送は除く。

use super::swap::spec::check;
use super::swap::{Flaw, order};
use sake_raster::shown::Order;

/// 画面へ出せる 8 ビットずつの四つの形だけが並びを持つ。
#[kani::proof]
#[kani::unwind(1)]
fn dxgi_chain_formats() {
    let format: u32 = kani::any();
    match order(format) {
        Ok(Order::Rgba) => assert!(format == 28 || format == 29),
        Ok(Order::Bgra) => assert!(format == 87 || format == 91),
        Err(Flaw::Early(_)) => unreachable!(),
        Err(Flaw::Late(_) | Flaw::Unmeasured(_)) => assert!(!matches!(format, 28 | 29 | 87 | 91)),
    }
}

/// 通る説明は、標本が 1 か 4 の裏の面で、面の数は 1 から 16。順に入れ替える出し方は標本 1 つで面が 2 以上。
#[kani::proof]
#[kani::unwind(1)]
fn dxgi_chain_descriptions() {
    let desc: [u32; 12] = kani::any();
    let [width, height, format, stereo, samples, quality, usage, buffers, scaling, effect, alpha, flags] = desc;
    let expected: u32 = kani::any();
    if check(desc, expected).is_ok() {
        assert!((height != 0 || width == 0) && matches!(samples, 1 | 4) && (1..=16).contains(&buffers) && order(format).is_ok());
        assert!(stereo == 0 && quality == 0 && usage & !0x4B0 == 0 && scaling == 0 && matches!(effect, 0 | 1 | 3 | 4) && alpha == expected && matches!(flags, 0 | 2));
        assert!(!matches!(effect, 3 | 4) || buffers >= 2 && samples == 1);
    }
}
