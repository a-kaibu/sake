use super::{Channel, Pair, Share, mixed};

/// 任意の画素の値 (5 ビットと 8 ビットの成分) で、混ぜた各成分が割合の和の切り捨て (5 ビットの半分ずつは、それぞれの半分の
/// 切り捨ての和) で、成分の外のビットが 0 であること。
#[kani::proof]
#[kani::unwind(4)]
fn gdi_mixed() {
    let (one, other): (u32, u32) = kani::any();
    let five: bool = kani::any();
    let (channel, bits) = if five { (Channel::Five, 5) } else { (Channel::Eight, 8) };
    let place = kani::any_where(|&place: &u32| place < 3);
    let part = |value: u32| value >> (bits * place) & ((1 << bits) - 1);
    let (image, partner) = (part(one), part(other));
    for (share, expected) in [(Share::Half, if five { image / 2 + partner / 2 } else { (image + partner) / 2 }), (Share::Quarter, (image * 3 + partner) / 4)] {
        let whole = mixed(Pair { image: one, partner: other }, channel, share);
        assert_eq!(part(whole), expected);
        assert_eq!(whole >> (bits * 3), 0);
    }
}
