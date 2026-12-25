//! Direct3D 7 までの画素の経路の性質: 点を一つ描いて、アルファテスト・深度テスト・ブレンドが書く画素を確かめる。
//!
//! 絶対の値が Windows と同じかは `guest/d3d7*.golden` と `sake-ci kikizake` の d3d7 の組が確かめる。

use proptest::prelude::*;
use sake_raster::fixed3d::Compare;
use sake_raster::soft3d::output::{AlphaTest, Blend, Deep, Depth, Factor, clear_raw};
use sake_raster::soft3d::paint::{Pipe, Shading, rasterize_point};
use sake_raster::soft3d::stage::{Argument, Operation, Stage, Step};
use sake_raster::soft3d::texture::{Address, Between, Level, Texture, Within};
use sake_raster::soft3d::vertex::Vertex;
use sake_raster::surface::plane::{Format, Plane, Rect};

#[cfg(test)]
mod soft3d {
    use super::*;

    const SHADING: Shading = Shading { dither: false, specular: false };

    fn vertex(color: u32) -> Vertex {
        Vertex { at: [1.0, 1.0], z: 0.5, rhw: 1.0, color, specular: 0, texture: [0.0, 0.0] }
    }

    /// 2×2 の 16 ビットの面の画素 (1, 1) に点を描いた後の生の値。
    fn painted(old: u32, color: u32, blend: Option<Blend>, alpha_test: Option<AlphaTest>) -> Option<u32> {
        let plane = Plane::surface(2, 2, Format::Rgb565)?;
        let mut bytes = vec![0; usize::try_from(plane.bytes()).ok()?];
        plane.put(&mut bytes, 1, 1, old)?;
        let mut pipe = Pipe { texture: None, blend, alpha_test, depth: None, fog: None };
        rasterize_point(&mut bytes, plane, (&vertex(color), SHADING), Rect { left: 0, top: 0, right: 2, bottom: 2 }, &mut pipe).ok()?;
        plane.get(&bytes, 1, 1)
    }

    fn compare() -> impl Strategy<Value = Compare> {
        (1u32..=8).prop_filter_map("比べ方", Compare::of)
    }

    proptest! {
        #[test]
        fn a_point_stores_the_cleared_color(old in 0u32..0x1_0000, color: u32) {
            prop_assert_eq!(painted(old, color, None, None), clear_raw(Format::Rgb565, color));
        }

        #[test]
        fn a_failed_alpha_test_keeps_the_pixel(old in 0u32..0x1_0000, color: u32, compare in compare(), reference in 0u32..300) {
            let test = AlphaTest { compare, reference };
            let expected = if compare.holds((color >> 24) << 8, reference.saturating_mul(256)) { clear_raw(Format::Rgb565, color) } else { Some(old) };
            prop_assert_eq!(painted(old, color, None, Some(test)), expected);
        }

        #[test]
        fn blending_zero_into_one_keeps_the_pixel(old in 0u32..0x1_0000, color: u32) {
            let keep = Blend { source: Factor::Zero, target: Factor::One };
            prop_assert_eq!(painted(old, color, Some(keep), None), Some(old));
        }

        #[test]
        fn blending_one_into_zero_stores_the_source(old in 0u32..0x1_0000, color: u32) {
            let replace = Blend { source: Factor::One, target: Factor::Zero };
            prop_assert_eq!(painted(old, color, Some(replace), None), clear_raw(Format::Rgb565, color));
        }

        #[test]
        fn a_depth_test_writes_only_when_it_holds(stored in 0u32..0x1_0000, compare in compare(), write: bool) {
            let target = Plane::surface(2, 2, Format::Rgb565);
            prop_assert!(target.is_some());
            let Some(plane) = target else { return Ok(()) };
            let (mut pixels, mut depths) = (vec![0; 16], vec![0; 16]);
            prop_assert!(plane.put(&mut depths, 1, 1, stored).is_some());
            let mut depth = Depth { format: Deep::Sixteen, bytes: &mut depths, plane, write, compare };
            let mut pipe = Pipe { texture: None, blend: None, alpha_test: None, depth: Some(&mut depth), fog: None };
            let view = Rect { left: 0, top: 0, right: 2, bottom: 2 };
            prop_assert!(rasterize_point(&mut pixels, plane, (&vertex(0x00ff_ffff), SHADING), view, &mut pipe).is_ok());
            let drawn = plane.get(&pixels, 1, 1) != Some(0);
            let after = plane.get(&depths, 1, 1);
            // 書くのは、描いて書き込みが有効なときだけ。書いた深度は、元の深度との比較を通る値。
            prop_assert!(drawn && write || after == Some(stored));
            if drawn && write {
                prop_assert!(after.is_some_and(|value| compare.holds(value, stored)));
            }
        }
    }

    fn step(operation: u32, first: u32, second: u32) -> Step {
        Step { operation: Operation::of_color(operation), arguments: [Argument::of(first), Argument::of(second)] }
    }

    /// 4×4 の 1 段の面に、各画素の番号を書いたテクスチャ。
    fn numbered(bytes: &mut [u8], plane: Plane) -> Option<()> {
        for y in 0..4 {
            for x in 0..4 {
                plane.put(bytes, x, y, y.wrapping_mul(4).wrapping_add(x))?;
            }
        }
        Some(())
    }

    fn sampled(address: Address, at: [i64; 2]) -> Option<[u32; 4]> {
        let plane = Plane::surface(4, 4, Format::Rgb32)?;
        let mut bytes = vec![0; usize::try_from(plane.bytes()).ok()?];
        numbered(&mut bytes, plane)?;
        let stage = Stage { color: step(2, 2, 0), alpha: step(2, 2, 0), factor: 0 };
        let levels = vec![Level { bytes: &bytes, plane }];
        let texture = Texture { levels, format: Format::Rgb32, colors: &[], stage, address: [address; 2], magnified: Within::Nearest, reduced: Within::Nearest, between: Between::First, bias: 0.0, least: 0, perspective: true, wound: [false; 2], key: None };
        texture.sample(at, 0)
    }

    proptest! {
        /// 繰り返しと裏返しと端止めは、面の一枚分 (2^36) ずらした座標で同じ画素か、端の画素を読む。
        #[test]
        fn addressing_repeats(x in -(8i64 << 36)..(8i64 << 36), y in -(8i64 << 36)..(8i64 << 36)) {
            const ONE: i64 = 1 << 36;
            prop_assert_eq!(sampled(Address::Wrap, [x, y]), sampled(Address::Wrap, [x.wrapping_add(ONE), y.wrapping_sub(ONE)]));
            prop_assert_eq!(sampled(Address::Mirror, [x, y]), sampled(Address::Mirror, [x.wrapping_add(ONE.wrapping_mul(2)), y.wrapping_sub(ONE.wrapping_mul(2))]));
            prop_assert_eq!(sampled(Address::Clamp, [x, y]), sampled(Address::Clamp, [x.clamp(0, ONE.wrapping_sub(1)), y.clamp(0, ONE.wrapping_sub(1))]));
        }

        /// 段の演算の答えは、引数がどうでも 8 ビットに収まる。
        #[test]
        fn stages_stay_in_bytes(codes in any::<[u32; 6]>(), factor: u32, texel in any::<[u8; 4]>(), vertex in any::<[u8; 4]>()) {
            let [color, first, second, alpha, third, fourth] = codes;
            let stage = Stage { color: step(color % 24, first, second), alpha: step(alpha % 24, third, fourth), factor };
            let out = stage.shaded(texel.map(u32::from), vertex.map(u32::from));
            prop_assert!(out.iter().all(|value| *value <= 255));
        }
    }
}
