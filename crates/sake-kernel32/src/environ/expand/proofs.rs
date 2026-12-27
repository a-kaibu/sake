//! ExpandEnvironmentStringsA の大きさの規則 (`fit`) の、任意の単位の数・バイトの数・書き先の大きさについての性質。
//! 展開そのものと Windows 実機との照合は guest/expandenv.c の縦断試験。

use crate::environ::expand::Fit;
use crate::environ::expand::fit;

/// 範囲: expand::fit: 任意の UTF-16 の単位の数・バイトの数・書き先の大きさ。三つの答えと 32 ビットの終わり。
#[kani::proof]
#[kani::unwind(1)]
fn expand_fit_rule() {
    let units: u32 = kani::any();
    let bytes: u32 = kani::any();
    let size: u32 = kani::any();
    match fit(units, bytes, size) {
        None => assert!(size <= units && bytes == u32::MAX),
        Some(Fit::WideShort(answer)) => assert!(size <= units && answer == bytes + 1),
        Some(Fit::AnsiShort(answer)) => assert!(size > units && size < bytes && answer == bytes),
        // 全てを書くのは、書き先が UTF-16 の単位の数より大きく、0 を含むバイトの全てが収まるときだけ。
        Some(Fit::Written(answer)) => assert!(size > units && size >= bytes && answer == bytes),
    }
}
