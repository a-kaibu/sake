//! 書式の旗の性質。Windows 実機との照合は guest/cryptdec.c の縦断試験。

use super::{Attempt, PERCENT_ESCAPE, STRICT, attempts};
use crate::win::crypt32::base64::Alphabet;

/// 任意の旗の語で、試みが在るのは 0 から 0xD の書式に CRYPT_STRING_STRICT と CRYPT_STRING_PERCENTESCAPE を足したものだけで、BINARY は
/// 最後の試みにだけ在る。初めの印の字が何でも同じ。
#[kani::proof]
#[kani::unwind(6)]
fn crypt_decode_attempts() {
    let flags: u32 = kani::any();
    let marked = match kani::any::<u8>() {
        0 => None,
        1 => Some(Alphabet::Url),
        _ => Some(Alphabet::Standard),
    };
    let found = attempts(flags, marked);
    assert_eq!(found.is_empty(), flags & !(STRICT | PERCENT_ESCAPE) > 0xD);
    assert!(found.len() <= 4);
    for at in 0..found.len() {
        assert!(found[at].1 != Attempt::Binary || at + 1 == found.len());
        assert!(found[at].0 <= 0xD);
    }
}
