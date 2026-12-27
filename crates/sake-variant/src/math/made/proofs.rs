//! 答えの置き場所に書くバイトの性質。Windows 実機との照合は guest/varspot.c の縦断試験。

use super::Made;
use crate::decimal::Words;

/// 任意の四語は、続けて並べれば元の 16 バイト。
#[kani::proof]
#[kani::unwind(17)]
fn oleaut_made_words() {
    let words: [u32; 4] = kani::any();
    let made = Made::whole(Words(words));
    assert_eq!((made.head.len(), made.data.len()), (8, 8));
    let at: usize = kani::any();
    kani::assume(at < 16);
    let byte = if at < 8 { made.head[at] } else { made.data[at - 8] };
    assert_eq!(byte, words[at / 4].to_le_bytes()[at % 4]);
}
