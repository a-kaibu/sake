use super::{Head, len, valid};

/// どの数でも大きさは頭と部分の 4 バイトずつで、正しい SID は版の下の 4 ビットが 1 で 68 バイトまで。
#[kani::proof]
#[kani::unwind(1)]
fn sid_shape() {
    let (revision, count): (u8, u8) = (kani::any(), kani::any());
    assert_eq!(len(count), 8 + 4 * usize::from(count));
    assert_eq!(valid(Head { revision, count }), revision % 16 == 1 && count <= 15);
    assert!(!valid(Head { revision, count }) || len(count) <= 68);
}
