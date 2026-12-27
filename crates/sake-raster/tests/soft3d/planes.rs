//! 平面の式と、切り取りと、段の演算と、覆いの性質。

use super::*;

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
