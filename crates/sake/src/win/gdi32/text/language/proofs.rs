//! 詰め幅の表の判定の証明。

use super::listed;
use crate::win::gdi32::text::ttf::Reader;

/// 副表が二つまでの任意の表で、形 0 の最初の副表の組の数だけが答えを決めること。
#[kani::proof]
#[kani::unwind(4)]
fn gdi_kerning_listed() {
    let mut table: [u8; 20] = kani::any();
    table[2] = 0;
    kani::assume(table[3] <= 2);
    // 一つ目の副表の長さは 8 バイト。
    table[6] = 0;
    table[7] = 8;
    let word = |at: usize| u16::from_be_bytes([table[at], table[at + 1]]);
    let answer = listed(&Reader { bytes: &table });
    if word(0) != 0 {
        assert!(answer.is_none());
        return;
    }
    let count = word(2);
    let wanted = if count >= 1 && table[8] == 0 {
        word(10) != 0
    } else if count == 2 && table[16] == 0 {
        word(18) != 0
    } else {
        false
    };
    assert!(answer == Some(wanted));
}
