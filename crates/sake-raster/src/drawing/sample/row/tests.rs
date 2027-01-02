use proptest::prelude::*;

use super::*;

const ADDRESSES: [Address; 2] = [Address::Wrap, Address::Clamp];

proptest! {
    /// 端に掛かる画素も含めて、一般の標本の色を最も近いバイトにしたものと同じ。
    #[test]
    fn a_row_holds_the_colour_of_each_sample(
        width in 1u16..6,
        height in 1u16..6,
        texels in prop::collection::vec(any::<[u8; 4]>(), 36),
        across in 0usize..2,
        down in 0usize..2,
        alpha in any::<bool>(),
        u in -4.0f32..10.0,
        v in -4.0f32..10.0,
    ) {
        let address = [ADDRESSES.get(across).copied().unwrap_or(Address::Wrap), ADDRESSES.get(down).copied().unwrap_or(Address::Wrap)];
        let texture = Texture { width, height, texels: &texels, alpha, address, filter: Filter::Linear, mixing: Mixing::Fine };
        let row = texture.row(v);
        // 二行が内なら行を作れる。
        let (top, _) = Texture::step(v);
        prop_assert_eq!(row.is_some(), top >= 0 && top.saturating_add(1) < i32::from(height));
        if let Some(row) = row {
            let [blue, green, red, _] = texture.sample(u, v);
            prop_assert_eq!(row.pixel(u), [nearest_byte(blue), nearest_byte(green), nearest_byte(red), 0]);
        }
    }
}

/// 区画の丸めは、あり得る全ての和で、割合にしてから最も近いバイトにしたものと同じ。
#[test]
fn the_lanes_round_like_the_shares() {
    for eighths in 0..=u16::from(u8::MAX) * 128 {
        let want = nearest_byte(mixed_share(eighths));
        // 区画の隣に最大の値があっても変わらない。
        let full = u64::from(u8::MAX) * 1024;
        let sum = u64::from(eighths) * 8 + 7;
        assert_eq!(bytes(sum | full << LANE | sum << (2 * LANE)), [want, u8::MAX, want, 0], "{eighths}");
        assert_eq!(bytes(full | sum << LANE), [u8::MAX, want, 0, 0], "{eighths}");
    }
}
