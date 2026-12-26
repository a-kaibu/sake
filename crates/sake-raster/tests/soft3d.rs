//! Direct3D 7 までの画素の経路の性質: 点を一つ描いて、アルファテスト・深度テスト・ブレンドが書く画素を確かめる。
//!
//! 絶対の値が Windows と同じかは `guest/d3d7*.golden` と `sake-ci kikizake` の d3d7 の組が確かめる。

use sake_raster::geom::{Point, Size};
use proptest::prelude::*;
use sake_raster::fixed3d::Compare;
use sake_raster::soft3d::clip::small_f32;
use sake_raster::soft3d::level::{Cover, Ladder};
use sake_raster::soft3d::light::{Bare, Camera, Light, Material, Rig, Source, Sources};
use sake_raster::soft3d::output::{AlphaTest, Blend, Deep, Depth, Factor, clear_raw};
use sake_raster::soft3d::near::Scale;
use sake_raster::soft3d::paint::{Fill, Pipe, Shading, rasterize_line, rasterize_point, rasterize_polygon};
use sake_raster::soft3d::planes::{Dots, Given, Span, Values};
use sake_raster::soft3d::range::{Side, cut_line, cut_triangle, whole_triangle};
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
        let plane = Plane::surface(Size { width: 2, height: 2 }, Format::Rgb565)?;
        let mut bytes = vec![0; usize::try_from(plane.bytes()).ok()?];
        plane.put(&mut bytes, Point { x: 1, y: 1 }, old)?;
        let mut pipe = Pipe { texture: None, blend, alpha_test, depth: None, fog: None };
        rasterize_point(&mut bytes, plane, (&vertex(color), SHADING), Rect { left: 0, top: 0, right: 2, bottom: 2 }, &mut pipe).ok()?;
        plane.get(&bytes, Point { x: 1, y: 1 })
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
            let target = Plane::surface(Size { width: 2, height: 2 }, Format::Rgb565);
            prop_assert!(target.is_some());
            let Some(plane) = target else { return Ok(()) };
            let (mut pixels, mut depths) = (vec![0; 16], vec![0; 16]);
            let holds = plane.put(&mut depths, Point { x: 1, y: 1 }, stored).is_some();
            prop_assert!(holds);
            let mut depth = Depth { format: Deep::Sixteen, bytes: &mut depths, plane, write, compare };
            let mut pipe = Pipe { texture: None, blend: None, alpha_test: None, depth: Some(&mut depth), fog: None };
            let view = Rect { left: 0, top: 0, right: 2, bottom: 2 };
            prop_assert!(rasterize_point(&mut pixels, plane, (&vertex(0x00ff_ffff), SHADING), view, &mut pipe).is_ok());
            let drawn = plane.get(&pixels, Point { x: 1, y: 1 }) != Some(0);
            let after = plane.get(&depths, Point { x: 1, y: 1 });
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
                plane.put(bytes, Point { x, y }, y.wrapping_mul(4).wrapping_add(x))?;
            }
        }
        Some(())
    }

    fn sampled(address: Address, at: [i64; 2]) -> Option<[u32; 4]> {
        let plane = Plane::surface(Size { width: 4, height: 4 }, Format::Rgb32)?;
        let mut bytes = vec![0; usize::try_from(plane.bytes()).ok()?];
        numbered(&mut bytes, plane)?;
        Texture { address: [address; 2], ..textured(vec![Level { bytes: &bytes, plane }], Between::First) }.sample(at, 0)
    }

    /// 段 `levels` の、一番近いテクセルを読むテクスチャ。
    fn textured(levels: Vec<Level<'_>>, between: Between) -> Texture<'_> {
        let stage = Stage { color: step(2, 2, 0), alpha: step(2, 2, 0), factor: 0 };
        Texture { levels, format: Format::Rgb32, colors: &[], stage, address: [Address::Wrap; 2], magnified: Within::Nearest, reduced: Within::Nearest, between, bias: 0.0, least: 0, perspective: true, wound: [false; 2], key: None }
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

    const IDENTITY: [u32; 16] = {
        const ONE: u32 = 0x3f80_0000;
        [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE]
    };

    fn rig(lights: Vec<Light>, material: [f32; 17]) -> Rig {
        let all = Source::Material;
        Rig::new(lights, Material::read(&material.map(f32::to_bits)), Sources { diffuse: all, ambient: all, specular: all, emissive: all }, Camera::new(&IDENTITY, false))
    }

    proptest! {
        /// 灯っている光の無い頂点の色は、環境光と放つ色だけで決まり、法線と位置に依らない。
        #[test]
        fn unlit_vertices_ignore_their_shape(at in any::<[i16; 3]>(), normal in any::<[i16; 3]>(), material in any::<[u8; 17]>(), ambient: u32, color: u32) {
            let mut rig = rig(Vec::new(), material.map(|part| f32::from(part) / 128.0));
            rig.ambient = ambient;
            let still = Bare { at: [0.0; 3], normal: [0.0; 3], color, specular: 0 };
            let moved = Bare { at: at.map(f32::from), normal: normal.map(f32::from), ..still };
            prop_assert_eq!(rig.shade(&still), rig.shade(&moved));
        }

        /// 鏡面を求めないなら、方向光のどの向きでも鏡面の色の赤・緑・青は 0。
        #[test]
        fn dull_rigs_have_no_specular(way in any::<[i8; 3]>(), normal in any::<[i8; 3]>(), color: u32) {
            let mut words = [0u32; 26];
            words[0] = 3;
            for (slot, part) in words[1..4].iter_mut().zip([1.0f32; 3]) {
                *slot = part.to_bits();
            }
            for (slot, part) in words[16..19].iter_mut().zip(way) {
                *slot = f32::from(part).to_bits();
            }
            let lights = Light::read(&words, &IDENTITY).ok().flatten().into_iter().collect();
            let rig = rig(lights, [0.5; 17]);
            let bare = Bare { at: [0.0, 0.0, 1.0], normal: normal.map(f32::from), color, specular: color };
            let [_, specular] = rig.shade(&bare);
            prop_assert_eq!(specular, color & 0xff00_0000);
        }
    }

    /// 画面の位置と深度の頂点。位置は 8 分の一、深度は 1024 分の一の刻み。
    fn placed() -> impl Strategy<Value = Vertex> {
        ([-64..=64i16, -64..=64i16], prop_oneof![-1024..=2048i16, Just(0), Just(1024)]).prop_map(|(at, z)| Vertex { at: at.map(|at| f32::from(at) / 8.0), z: f32::from(z) / 1024.0, ..vertex(0) })
    }

    /// 頂点の列の、符号付きの面積の二倍。
    fn area(corners: &[Vertex]) -> f64 {
        let next = corners.iter().cycle().skip(1);
        corners.iter().zip(next).map(|(from, to)| {
            let ([x0, y0], [x1, y1]) = (from.at.map(f64::from), to.at.map(f64::from));
            x0 * y1 - x1 * y0
        }).sum()
    }

    /// 深度が `depths` の三角形の、深度が `bound` より小さい部分の面積の割合。
    fn below(mut depths: [f64; 3], bound: f64) -> f64 {
        depths.sort_by(f64::total_cmp);
        let [least, middle, most] = depths;
        if bound <= least {
            0.0
        } else if bound >= most {
            1.0
        } else if bound <= middle {
            (bound - least) * (bound - least) / ((middle - least) * (most - least))
        } else {
            1.0 - (most - bound) * (most - bound) / ((most - least) * (most - middle))
        }
    }

    proptest! {
        /// 深度の範囲で切った線は、元の線の深度が 0 から 1 の部分。
        #[test]
        fn cut_lines_keep_the_part_in_range(from in placed(), to in placed()) {
            let (low, high) = (from.z.min(to.z), from.z.max(to.z));
            let Some(cut) = cut_line([from, to]) else {
                prop_assert!(high < 0.0 || low >= 1.0, "{low} から {high}");
                return Ok(());
            };
            prop_assert!(high >= 0.0 && low <= 1.0);
            for (tip, end) in cut.iter().zip([from, to]) {
                prop_assert_eq!(tip.z, end.z.clamp(0.0, 1.0));
                if tip.z == end.z {
                    prop_assert_eq!(tip.at, end.at);
                    continue;
                }
                let share = f64::from(tip.z - from.z) / f64::from(to.z - from.z);
                for ((at, start), stop) in tip.at.iter().zip(from.at).zip(to.at) {
                    prop_assert!((f64::from(*at) - (f64::from(start) + f64::from(stop - start) * share)).abs() < 1.0e-3);
                }
            }
        }

        /// 深度の範囲で切った三角形は、元の三角形の深度が 0 から 1 の部分。元の辺でない辺は、どちらかの境の上にある。
        #[test]
        fn cut_triangles_keep_the_part_in_range(corners in [placed(), placed(), placed()]) {
            let depths = corners.map(|corner| corner.z);
            let Some(sides) = cut_triangle(&corners) else {
                prop_assert!(depths.iter().all(|z| (0.0..=1.0).contains(z)));
                return Ok(());
            };
            let cut: Vec<Vertex> = sides.iter().map(|side| side.vertex).collect();
            prop_assert!(cut.iter().all(|corner| (0.0..=1.0).contains(&corner.z)));
            let depths = depths.map(f64::from);
            // どの頂点も奥の境の上か外の図形は描かない。
            let part = if depths.iter().all(|z| *z >= 1.0) { 0.0 } else { below(depths, 1.0) - below(depths, 0.0) };
            prop_assert!((area(&cut) - area(&corners) * part).abs() < 0.05, "{} と {}", area(&cut), area(&corners) * part);
            for (side, next) in sides.iter().zip(sides.iter().cycle().skip(1)) {
                let bounds = [0.0, 1.0];
                prop_assert!(side.own || bounds.iter().any(|bound| side.vertex.z == *bound && next.vertex.z == *bound));
                let is_cut = side.spills && next.spills && side.vertex.z == next.vertex.z;
                prop_assert!(!(is_cut && side.own));
                prop_assert!(!side.spills || bounds.contains(&side.vertex.z));
                prop_assert!(side.spills || corners.iter().any(|corner| corner.at == side.vertex.at && corner.z == side.vertex.z));
            }
        }

        /// 段の演算の番号は、アルファに番号の式を掛ける。色だけの二つ (18・19) と知らない番号は、アルファを変えない。
        #[test]
        fn alpha_operations_follow_their_formulas(code in 0..=24u32, texel: u8, vertex: u8, weight: u8) {
            let argument = |code: u32| Argument::of(code);
            let alpha = Step { operation: Operation::of_alpha(code), arguments: [argument(2), argument(0)] };
            let stage = Stage { color: step(1, 2, 0), alpha, factor: u32::from(weight) << 24 };
            let [.., made] = stage.shaded([0, 0, 0, texel.into()], [0, 0, 0, vertex.into()]);
            let [t, d, f] = [texel, vertex, weight].map(|value| f64::from(value) / 255.0);
            let blended = |share: f64| t * share + d * (1.0 - share);
            let half = 128.0 / 255.0;
            let expected = match code {
                2 => t,
                4 => t * d,
                5 => t * d * 2.0,
                6 => t * d * 4.0,
                7 => t + d,
                8 => t + d - half,
                9 => (t + d - half) * 2.0,
                // 実機の減算のアルファは、和の下の 8 ビット。
                10 => f64::from(texel.wrapping_add(vertex)) / 255.0,
                11 => t + (1.0 - t) * d - d,
                12 => blended(d),
                13 => blended(t),
                14 => blended(f),
                15 => t + d * (1.0 - t),
                _ => d,
            };
            prop_assert!((f64::from(made) - expected.clamp(0.0, 1.0) * 255.0).abs() <= 5.0, "{code}: {made} と {expected}");
            prop_assert_eq!(Operation::of_color(code) == Operation::of_alpha(code), !matches!(code, 18 | 19));
        }

        /// ビューポートの大きさは、16 ビットの数ならそのままの値、他は 0。
        #[test]
        fn wide_sizes_are_nothing(value in prop_oneof![any::<u32>(), 0..=0x2_0000u32]) {
            let expected = u16::try_from(value).map_or(0.0, f64::from);
            prop_assert_eq!(f64::from(small_f32(value)), expected);
        }

        /// 線と点の rhw は、1 を超える頂点があるときだけ、一番大きい頂点が 0.95 になるように揃える。
        #[test]
        fn thin_shapes_scale_only_near_ones(most in prop_oneof![0.0f32..2.0, 0.0f32..1.0e6]) {
            let scale = Scale::thin(most);
            if most <= 1.0 {
                prop_assert_eq!(scale, Scale::WHOLE);
            } else {
                prop_assert!((scale.place * most - 0.95).abs() < 1.0e-6 && (scale.weight * most - 0.95).abs() < 1.0e-6 && scale.weight <= scale.place);
            }
        }

        /// 巻いた座標は、初めの頂点から半周の中へ一周だけ動かし、巻かない座標は変えない。遠近の無いテクスチャは rhw を 1 にする。
        #[test]
        fn wound_coordinates_take_the_short_way(places in prop::array::uniform3(prop::array::uniform2(0..=64u8)), rhw in 0.1f32..4.0, wound: [bool; 2], perspective: bool) {
            let corners = places.map(|place| Vertex { rhw, texture: place.map(|at| f32::from(at) / 64.0), ..vertex(7) });
            let texture = Texture { perspective, wound, ..textured(Vec::new(), Between::First) };
            let laid = texture.laid(corners);
            let [first, ..] = corners;
            for (made, given) in laid.iter().zip(&corners) {
                prop_assert_eq!(made.rhw, if perspective { rhw } else { 1.0 });
                prop_assert_eq!((made.at, made.z, made.color, made.specular), (given.at, given.z, given.color, given.specular));
                for (((made, given), first), wound) in made.texture.iter().zip(given.texture).zip(first.texture).zip(wound) {
                    let turns = made - given;
                    let is_right = if wound { (made - first).abs() <= 0.5 && [-1.0, 0.0, 1.0].contains(&turns) } else { turns == 0.0 };
                    prop_assert!(is_right);
                }
            }
        }

        /// 段を選ばないテクスチャは平らに貼り、選ぶなら一番大きい段の大きさと段の数から深さを求める。
        #[test]
        fn covers_describe_the_levels([wide, tall] in [1..=64u32, 1..=64u32], count in 0..4usize, between in prop::sample::select(vec![Between::First, Between::Nearest, Between::Linear]), bias in -4.0f32..4.0, least in 0..4u32) {
            let plane = Plane::surface(Size { width: wide, height: tall }, Format::Rgb565);
            let levels: Vec<Level<'_>> = plane.into_iter().cycle().take(count).map(|plane| Level { bytes: &[], plane }).collect();
            let texture = Texture { bias, least, ..textured(levels, between) };
            let size = [wide, tall].map(small_f32);
            let ladder = i64::try_from(count).ok().filter(|levels| *levels > 0).map(|levels| Cover::Laddered(Ladder { size, levels, bias, least: least.into() }));
            prop_assert_eq!(texture.cover(), if between == Between::First { Some(Cover::Flat) } else { ladder });
        }

        /// 帯の画素は、始まりから横へ一つずつ進み、値は画素の数だけ変化を足した値。
        #[test]
        fn dots_walk_the_band([x, y] in any::<[i16; 2]>(), length in 0..20i64, back: bool, colors: [[u8; 4]; 2], speculars: [[u8; 3]; 2], [near, far] in any::<[u16; 2]>()) {
            let values = |color, specular, depth: u16| Values::new(Given { color, specular, fog: 0.0, depth: f32::from(depth), rhw: 1.0, scale: Scale::WHOLE, texture: [0.0; 2] });
            let ([first, change], [gleam, shift]) = (colors, speculars);
            let span = Span { x: x.into(), y: y.into(), length, back, start: values(first, gleam, near), change: values(change, shift, far), down: None };
            let Ok(mut dots) = Dots::new(span, Cover::Bare) else { return Err(TestCaseError::fail("範囲の外")) };
            for at in 0..length {
                let Ok(Some(dot)) = dots.dot() else { return Err(TestCaseError::fail("足りない")) };
                prop_assert_eq!((dot.x, dot.y), (i64::from(x).strict_add(if back { at.strict_neg() } else { at }), i64::from(y)));
                let along = |start: u8, change: u8| i64::from(start).strict_add(at.strict_mul(change.into())) & 0xFF;
                let words = dot.words.iter().chain(&dot.specular).map(|word| i64::from(*word));
                let expected = first.iter().chain(&gleam).zip(change.iter().chain(&shift)).map(|(start, change)| along(*start, *change).strict_mul(256));
                prop_assert!(words.eq(expected));
                prop_assert_eq!(i64::from(dot.depth), i64::from(near).strict_add(at.strict_mul(far.into())));
            }
            prop_assert_eq!(dots.dot(), Ok(None));
        }
    }

    /// 大きさ 16 の面へ `act` が描いた画素 (列、行)。
    fn touched<F: FnOnce(&mut [u8], Plane, Rect, &mut Pipe<'_>) -> bool>(view: Rect, act: F) -> Option<Vec<[f64; 2]>> {
        let plane = Plane::surface(Size { width: 16, height: 16 }, Format::Rgb565)?;
        let mut bytes = vec![0; usize::try_from(plane.bytes()).ok()?];
        let mut pipe = Pipe { texture: None, blend: None, alpha_test: None, depth: None, fog: None };
        if !act(&mut bytes, plane, view, &mut pipe) {
            return None;
        }
        let mut found = Vec::new();
        for y in 0..16u32 {
            for x in 0..16u32 {
                if plane.get(&bytes, Point { x, y })? != 0 {
                    found.push([f64::from(x), f64::from(y)]);
                }
            }
        }
        Some(found)
    }

    const VIEW: Rect = Rect { left: 0, top: 0, right: 16, bottom: 16 };

    /// 線の画素の中心の、線分からの隔たりの上限: 進む向きに端から一画素、横に半画素。
    const REACH: f64 = 1.2;

    /// 画面の位置 (16 分の一の刻み)。
    fn spot() -> impl Strategy<Value = [f32; 2]> {
        prop::array::uniform2(-64..=320i16).prop_map(|at| at.map(|at| f32::from(at) / 16.0))
    }

    /// 点 `at` と線分の隔たり。
    fn away([x, y]: [f64; 2], [from, to]: [[f32; 2]; 2]) -> f64 {
        let ([x0, y0], [x1, y1]) = (from.map(f64::from), to.map(f64::from));
        let (across, down) = (x1 - x0, y1 - y0);
        let length = across * across + down * down;
        let share = if length > 0.0 { (((x - x0) * across + (y - y0) * down) / length).clamp(0.0, 1.0) } else { 0.0 };
        libm::hypot(x - (x0 + share * across), y - (y0 + share * down))
    }

    /// 線分 `ends` の上の、画面の端から離れた点の近くに、描いた画素が必ずあるか。
    /// 実機は、画面の外の負の位置から始まる傾き 1 の線を一画素ずらすので、その線だけは一画素遠くまで見る。
    fn covered(drawn: &[[f64; 2]], [from, to]: [[f32; 2]; 2]) -> bool {
        let lean = f64::from((to[0] - from[0]).abs() - (to[1] - from[1]).abs()).abs();
        let reach = if lean <= 0.125 { REACH + 1.0 } else { REACH };
        (0..=64u8).all(|step| {
            let share = f64::from(step) / 64.0;
            let at = [0, 1].map(|axis: usize| f64::from(from[axis]) * (1.0 - share) + f64::from(to[axis]) * share);
            let is_edge = at.iter().any(|at| !(1.0..=14.0).contains(at)) || [from, to].iter().any(|tip| libm::hypot(at[0] - f64::from(tip[0]), at[1] - f64::from(tip[1])) < 1.5);
            is_edge || drawn.iter().any(|[x, y]| libm::hypot(x - at[0], y - at[1]) <= reach)
        })
    }

    proptest! {
        /// 線は、隙間なく線分に沿った画素だけを、描く範囲の中に描く。終わりの画素を描かなくても、減るのは終わりの一つだけ。
        #[test]
        fn lines_follow_their_ends(ends in [spot(), spot()], right in 1..=16i32) {
            let view = Rect { right, ..VIEW };
            let line = |last: bool| touched(view, |bytes, plane, view, pipe| rasterize_line(bytes, plane, (ends.map(|at| Vertex { at, ..vertex(u32::MAX) }), SHADING), view, pipe, last).is_ok());
            let (Some(drawn), Some(open)) = (line(true), line(false)) else { return Err(TestCaseError::fail("描けない")) };
            for at in &drawn {
                prop_assert!(at[0] < f64::from(right) && away(*at, ends) < REACH, "{at:?}");
            }
            prop_assert!(right < 16 || covered(&drawn, ends));
            let missing: Vec<_> = drawn.iter().filter(|at| !open.contains(at)).collect();
            prop_assert!(open.iter().all(|at| drawn.contains(at)) && missing.len() <= 1);
            prop_assert!(missing.iter().all(|at| away(**at, [ends[1]; 2]) < 2.5));
        }

        /// 塗る三角形は、辺から離れた画素を、中なら全て塗り、外なら一つも塗らない。面の右の端に掛かる帯は次の行の初めへ続くので、そのときの初めの列は見ない。
        #[test]
        fn solid_triangles_fill_their_inside(ends in [spot(), spot(), spot()]) {
            let corners = ends.map(|at| Vertex { at, ..vertex(u32::MAX) });
            let sides = whole_triangle(&corners);
            let drawn = touched(VIEW, |bytes, plane, view, pipe| rasterize_polygon(bytes, plane, (&sides, SHADING), view, pipe, (Fill::Solid, true)).is_ok());
            let Some(drawn) = drawn else { return Err(TestCaseError::fail("描けない")) };
            let [a, b, c] = ends;
            let spills = ends.iter().any(|[x, _]| *x > 15.0);
            for y in 0..16u8 {
                for x in u8::from(spills)..16 {
                    let at = [f64::from(x), f64::from(y)];
                    if [[a, b], [b, c], [c, a]].iter().any(|ends| away(at, *ends) < REACH) {
                        continue;
                    }
                    let turn = |from: [f32; 2], to: [f32; 2]| {
                        let ([x0, y0], [x1, y1]) = (from.map(f64::from), to.map(f64::from));
                        (x1 - x0) * (at[1] - y0) - (y1 - y0) * (at[0] - x0)
                    };
                    let turns = [turn(a, b), turn(b, c), turn(c, a)];
                    let is_in = turns.iter().all(|turn| *turn > 0.0) || turns.iter().all(|turn| *turn < 0.0);
                    prop_assert_eq!(drawn.contains(&at), is_in, "{:?}", at);
                }
            }
        }

        /// 点だけの図形は全ての頂点を、辺だけの図形は元の辺だけを描く。切った三角形は五角形まである。
        #[test]
        fn hollow_shapes_draw_their_own_parts(corners in prop::collection::vec((spot(), any::<bool>()), 3..=5)) {
            let sides: Vec<Side> = corners.iter().map(|&(at, own)| Side { vertex: Vertex { at, ..vertex(u32::MAX) }, own, spills: false }).collect();
            let draw = |fill: Fill| touched(VIEW, |bytes, plane, view, pipe| rasterize_polygon(bytes, plane, (&sides, SHADING), view, pipe, (fill, true)).is_ok());
            let (Some(points), Some(edges)) = (draw(Fill::Points), draw(Fill::Edges)) else { return Err(TestCaseError::fail("描けない")) };
            let mut expected: Vec<[f64; 2]> = corners.iter().map(|(at, _)| at.map(|at| f64::from((at + 0.5).floor()))).filter(|at| at.iter().all(|at| (0.0..16.0).contains(at))).collect();
            expected.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
            expected.dedup();
            prop_assert_eq!(points, expected);

            let kept: Vec<[[f32; 2]; 2]> = sides.iter().zip(sides.iter().cycle().skip(1)).filter(|(side, _)| side.own).map(|(from, to)| [from.vertex.at, to.vertex.at]).collect();
            prop_assert!(edges.iter().all(|at| kept.iter().any(|ends| away(*at, *ends) < REACH)));
            prop_assert!(kept.iter().all(|ends| covered(&edges, *ends)));
        }
    }
}
