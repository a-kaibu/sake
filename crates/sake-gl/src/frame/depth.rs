//! 奥行きの値と、描く面の選び方。

use super::*;

/// glDrawBuffer の選ぶ色の面。
///
/// # 契約
/// - 後: 書く面 (前と裏が両方のこともある) @test(sides_choose_their_planes)
#[must_use]
pub const fn planes(format: Format, side: Side) -> &'static [Plane] {
    let double = matches!(format.buffers, Buffers::Double);
    match side {
        Side::Back | Side::BackLeft => &[Plane::Back],
        Side::Left | Side::FrontAndBack if double => &[Plane::Front, Plane::Back],
        Side::Front | Side::FrontLeft | Side::Left | Side::FrontAndBack => &[Plane::Front],
        Side::None | Side::FrontRight | Side::BackRight | Side::Right | Side::Aux0 | Side::Aux1 | Side::Aux2 | Side::Aux3 => &[],
    }
}

/// glReadBuffer の選ぶ色の面。
///
/// # 契約
/// - 後: 二枚の形式の裏を選んでいれば裏、他は前 @test(sides_choose_their_planes)
#[must_use]
pub const fn read_plane(side: Side) -> Plane {
    match side {
        Side::Back | Side::BackLeft => Plane::Back,
        Side::None | Side::Front | Side::FrontLeft | Side::Left | Side::FrontAndBack | Side::FrontRight | Side::BackRight | Side::Right | Side::Aux0 | Side::Aux1 | Side::Aux2 | Side::Aux3 => Plane::Front,
    }
}

/// 窓の奥行き `value` (0 から 1) の固定小数点。
///
/// # 契約
/// - 後: 32 ビットの面では 2^32 倍を切り捨てた値 (1.0 は 2^32)、16 ビットの面では 32767 倍を切り捨てて 2 倍した値。正規化した整数の面では [`Depth::most`] 倍を四捨五入した整数 @test(depths_become_fixed_points)
#[must_use]
pub(crate) fn fixed_depth(value: f32, depth: Depth) -> u64 {
    match depth {
        Depth::Bits32 => wide(f64::from(value).clamp(0.0, 1.0) * 4_294_967_296.0),
        Depth::Bits16 | Depth::Unorm16 | Depth::Unorm24 => u64::from(cleared_depth(f64::from(value), depth)),
    }
}

/// 塗りながら足した奥行き `value` の、面の値。
///
/// # 契約
/// - 後: 32 ビットの面では 2 倍した下位 32 ビット、16 ビットの面では上から 2 ビット目からの 15 ビットの 2 倍。正規化した整数の面では [`Depth::most`] 倍を四捨五入した整数 @test(depths_become_fixed_points)
#[must_use]
pub(crate) fn stored_depth(value: u32, depth: Depth) -> u64 {
    u64::from(match depth {
        Depth::Bits32 => value << 1,
        Depth::Bits16 => (value >> 15) & 0xfffe,
        // 塗る側は 2^31 を 1.0 として渡す。
        Depth::Unorm16 | Depth::Unorm24 => cleared_depth(f64::from(value) / 2_147_483_648.0, depth),
    })
}

/// 消す奥行き `value` (0 から 1) の固定小数点。
///
/// # 契約
/// - 後: 1 ビット少ない最も大きい値の倍を切り捨てて 2 倍した値。1.0 は 0xfffffffe (16 ビットの面では 0xfffe)。正規化した整数の面では [`Depth::most`] 倍を四捨五入した整数 @test(depths_become_fixed_points)
#[must_use]
pub(crate) fn cleared_depth(value: f64, depth: Depth) -> u32 {
    if let Some(most) = depth.most() {
        return word(wide(value.clamp(0.0, 1.0) * f64::from(most) + 0.5));
    }
    let most = match depth {
        Depth::Unorm16 | Depth::Unorm24 | Depth::Bits32 => 2_147_483_647.0,
        Depth::Bits16 => 32767.0,
    };
    word(wide(value.clamp(0.0, 1.0) * most) << 1)
}

/// 覚えている奥行き `value` の、0 から 1 の値。
///
/// # 契約
/// - 後: 32 ビットの面では 2^32 で割った値、16 ビットの面では 0xfffe で割った値。正規化した整数の面では [`Depth::most`] で割った値 @test(depths_become_fixed_points)
#[must_use]
pub(crate) fn depth_value(value: u64, depth: Depth) -> f32 {
    let [high, low] = [value >> 32, value & u64::from(u32::MAX)].map(|half| f64::from(word(half)));
    match depth {
        Depth::Bits32 => narrow(high + low / 4_294_967_296.0),
        Depth::Bits16 => narrow(low) / 65534.0,
        Depth::Unorm16 => narrow(low / 65535.0),
        Depth::Unorm24 => narrow(low / 16_777_215.0),
    }
}

const _: () = assert!(STENCIL_BITS == 8, "ステンシルの一画素は一バイト");

/// 色の番号の面か。
///
/// # 契約
/// - 後: 番号の形式なら真 @test(sides_choose_their_planes)
#[must_use]
pub const fn indexed(format: Format) -> bool {
    matches!(format.kind, Kind::Index)
}
