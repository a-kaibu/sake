use super::{At, Head, len, size, sub_authority_at, valid};

/// どの数でも大きさは頭と部分の 4 バイトずつで、正しい SID は版の下の 4 ビットが 1 で 68 バイトまで。
#[kani::proof]
#[kani::unwind(1)]
fn sid_shape() {
    let (revision, count): (u8, u8) = (kani::any(), kani::any());
    assert_eq!(len(count), 8 + 4 * usize::from(count));
    assert_eq!(valid(Head { revision, count }), revision % 16 == 1 && count <= 15);
    assert!(!valid(Head { revision, count }) || len(count) <= 68);
}

/// 全ての数で大きさは最後の部分の次の場所で、二つの大きさの関数は同じ。部分の場所は番号ごとに 4 バイトずつ進む。
#[kani::proof]
#[kani::unwind(1)]
fn sid_places() {
    let count: u8 = kani::any();
    assert_eq!(size(count), sub_authority_at(At(0), u32::from(count)));
    assert_eq!(usize::try_from(size(count)), Ok(len(count)));
    let (sid, index): (u32, u32) = (kani::any(), kani::any());
    assert_eq!(sub_authority_at(At(sid), index).wrapping_sub(sid), 8u32.wrapping_add(index.wrapping_mul(4)));
}
