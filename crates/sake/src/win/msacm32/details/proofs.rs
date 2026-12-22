//! 駆動部の説明の大きさの証明。Windows 実機との照合は guest/acmedge.c の縦断試験。

use super::full;
use crate::win::msacm32::needs::Text;

/// 構造体の大きさは、ANSI が ACMDRIVERDETAILSA の 920、UTF-16 が ACMDRIVERDETAILSW の 1800 バイト。
#[kani::proof]
#[kani::unwind(1)]
fn acm_details_sizes() {
    assert_eq!((full(Text::Ansi), full(Text::Wide)), (920, 1800));
}
