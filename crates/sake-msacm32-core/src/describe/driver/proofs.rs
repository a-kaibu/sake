//! 駆動部の説明の大きさの証明。Windows 実機との照合は guest/acmedge.c の縦断試験。

use sake_winapi::encoding::Encoding;
use sake_winapi::word::Word;

use super::size;

/// 構造体の大きさは、ANSI が ACMDRIVERDETAILSA の 920 (x64 は 924)、UTF-16 が ACMDRIVERDETAILSW の 1800 (x64 は 1804) バイト。
#[kani::proof]
#[kani::unwind(1)]
fn acm_details_sizes() {
    assert_eq!((size(Encoding::Ansi, Word::Narrow), size(Encoding::Wide, Word::Narrow)), (920, 1800));
    assert_eq!((size(Encoding::Ansi, Word::Wide), size(Encoding::Wide, Word::Wide)), (924, 1804));
}
