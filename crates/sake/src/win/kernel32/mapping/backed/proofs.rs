//! ファイルを裏にする写像の大きさ。Windows との照合は guest/filemapro.c の縦断試験。

use super::inside;
use super::len64;

/// 書き込みの切り出しは実体の外へ出ず、実体の中の部分を落とさない。
#[kani::proof]
#[kani::unwind(1)]
fn mapped_writes_stay_inside_the_backing() {
    let (whole, offset): (u64, u64) = (kani::any(), kani::any());
    let bytes: [u8; 8] = kani::any();
    let given: usize = kani::any();
    kani::assume(given <= bytes.len());
    match inside(whole, offset, &bytes[..given]) {
        Some(kept) => {
            let end = offset + len64(kept.len());
            assert!(end <= whole && (kept.len() == given || end == whole));
        }
        None => assert!(offset >= whole),
    }
}

