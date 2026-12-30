//! 駆動部の説明の大きさの証明。Windows 実機との照合は guest/acmedge.c の縦断試験。

use super::size;
use crate::describe::Text;

/// 構造体の大きさは、ANSI が ACMDRIVERDETAILSA の 920、UTF-16 が ACMDRIVERDETAILSW の 1800 バイト。
#[kani::proof]
#[kani::unwind(1)]
fn acm_details_sizes() {
    assert_eq!((size(Text::Ansi), size(Text::Wide)), (920, 1800));
}
