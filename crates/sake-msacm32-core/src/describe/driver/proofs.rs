//! 駆動部の説明の大きさの証明。Windows 実機との照合は guest/acmedge.c の縦断試験。

use sake_winapi::word::Word;

use super::size;
use crate::describe::Text;

/// 構造体の大きさは、ANSI が ACMDRIVERDETAILSA の 920 (x64 は 928)、UTF-16 が ACMDRIVERDETAILSW の 1800 (x64 は 1808) バイト。
#[kani::proof]
#[kani::unwind(1)]
fn acm_details_sizes() {
    assert_eq!((size(Text::Ansi, Word::Narrow), size(Text::Wide, Word::Narrow)), (920, 1800));
    assert_eq!((size(Text::Ansi, Word::Wide), size(Text::Wide, Word::Wide)), (928, 1808));
}
