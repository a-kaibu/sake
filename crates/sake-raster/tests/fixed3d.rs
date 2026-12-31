//! 固定の機能の三次元の描画の性質: 混ぜ方の番号は割合の式のとおりに混ざる、変換した頂点と画素シェーダーに渡す頂点は同じ画素になる、
//! 頂点の形の大きさと書く所は D3DFVF のビットだけで決まる。

#[cfg(test)]
mod fixed3d {
    use proptest::prelude::*;
    use sake_raster::fixed3d::{
        Blend, BlendCodes, CoordinateCodes, Coordinates, Cull, Fill, Filter, FilterCodes, Format, Layout, Output, Generation, Pipeline, PointRule, Process, Shaded, Shape, Space, Stage,
        Target, View, fvf_stride, mat_mul,
    };

    const SIDE: u16 = 8;
    /// 描く先の一画素のバイト。
    const PIXEL: usize = 4;

    /// 何も動かさない行列。
    fn identity() -> [f32; 16] {
        std::array::from_fn(|at| if at.is_multiple_of(5) { 1.0 } else { 0.0 })
    }

    fn plain() -> Space {
        Space { worlds: vec![identity()], indexed: None, view: identity(), projection: identity(), local: false, unit: false, light: None, haze: None, planes: Vec::new() }
    }

    fn whole() -> View {
        View { x: 0, y: 0, width: SIDE, height: SIDE, near: 0.0, far: 1.0 }
    }

    /// 頂点の色か、`gleams` なら反射の色を塗る装置。`specular` なら、さらに反射の色を足す。
    fn pipeline(blend: Option<Blend>, gleams: bool, specular: bool) -> Option<Pipeline<'static>> {
        let off = (1, [1, 2, 0]);
        let stage = |words| Stage::new(words, off, None, Coordinates::of(CoordinateCodes { index: 0, flags: 0 }, identity())?, ([0.0; 4], [0.0; 2]));
        let (first, rest) = (stage(if gleams { (2, [1, 4, 0]) } else { off })?, stage(off)?);
        Some(Pipeline {
            stages: std::array::from_fn(|index| if index == 0 { first.clone() } else { rest.clone() }),
            factor: 0,
            shader: None,
            flat: false,
            cull: Cull::of(1),
            wraps: [0; 8],
            fill: Fill::Solid,
            view: whole(),
            space: plain(),
            points: PointRule { size: 1.0, range: [0.0, 64.0], scale: None, sprite: false },
            output: Output { specular, fog: None, alpha: None, depth: None, stencil: None, blend, lanes: 0xF, range: [0.0, 1.0] },
            generation: Generation::Eight,
        })
    }

    /// 32 ビットの色 `old` で埋めた面へ `act` が描いた後のバイト。
    fn painted<F: FnOnce(&mut Target<'_>) -> Option<bool>>(old: u32, act: F) -> Option<Vec<u8>> {
        let pitch = usize::from(SIDE).checked_mul(PIXEL)?;
        let mut pixels = old.to_le_bytes().repeat(usize::from(SIDE).pow(2));
        let format = Format::of(21)?;
        act(&mut Target { width: SIDE, height: SIDE, pitch, format, pixels: &mut pixels, depths: None })?.then_some(pixels)
    }

    /// 番号 `code` の割合。値の組は、元・先・元のアルファ・先のアルファ。
    fn factor(code: u32, [source, target, opacity, held]: [f64; 4], is_alpha: bool) -> f64 {
        match code {
            1 | 15 => 0.0,
            2 | 14 => 1.0,
            3 => source,
            4 => 1.0 - source,
            5 => opacity,
            6 => 1.0 - opacity,
            7 => held,
            8 => 1.0 - held,
            9 => target,
            10 => 1.0 - target,
            _ => if is_alpha { 1.0 } else { opacity.min(1.0 - held) },
        }
    }

    fn color(word: u32) -> [f32; 4] {
        let [blue, green, red, alpha] = word.to_le_bytes();
        [red, green, blue, alpha].map(|byte| f32::from(byte) / 255.0)
    }

    /// 正しい頂点の形。欄は、位置の種類 (`places` から)・法線から反射の色までの印・組の数・組ごとの大きさの印。
    fn fvf(places: &'static [u32]) -> impl Strategy<Value = u32> {
        (prop::sample::select(places), 0..16u32, 0..=8u32, any::<u16>()).prop_map(|(place, flags, sets, counts)| {
            let used = u32::from(counts) & 1u32.unbounded_shl(sets.wrapping_mul(2)).wrapping_sub(1);
            place | flags << 4 | sets << 8 | used << 16
        })
    }

    const ANY: &[u32] = &[2, 4, 6, 8, 10];
    const PLACED: &[u32] = &[4];

    fn sets(fvf: u32) -> u32 {
        fvf >> 8 & 0xF
    }

    /// 組 `set` の座標の数。
    fn size(fvf: u32, set: u32) -> u32 {
        match fvf.wrapping_shr(set.wrapping_mul(2).wrapping_add(16)) & 3 {
            0 => 2,
            1 => 3,
            2 => 4,
            _ => 1,
        }
    }

    fn corner() -> impl Strategy<Value = ([f32; 3], u32, u32)> {
        ([-12..=12i8, -12..=12i8, -2..=10i8], any::<u32>(), any::<u32>()).prop_map(|([x, y, z], diffuse, specular)| ([f32::from(x) / 8.0, f32::from(y) / 8.0, f32::from(z) / 8.0], diffuse, specular))
    }

    proptest! {
        /// 混ぜ方の番号ごとに、画面の色は「元 × 割合」と「先 × 割合」を足すか引くか比べた値になる。12 と 13 は両方の割合を決める。
        #[test]
        fn blending_follows_the_factors(source in 1..=15u32, target in 1..=15u32, mix in 1..=5u32, new: u32, old: u32) {
            let blend = Blend::eight(BlendCodes { source, target, mix });
            prop_assert!(blend.is_some());
            let vertex = |x: f32, y: f32| Shaded { position: [x, y, 0.5, 1.0], diffuse: Some(color(new)), ..Shaded::default() };
            let square = [vertex(-1.0, 1.0), vertex(1.0, 1.0), vertex(-1.0, -1.0), vertex(1.0, -1.0)];
            let made = pipeline(blend, false, false).and_then(|pipeline| painted(old, |to| pipeline.draw_shaded(to, Shape::Strip, (&square, &[0, 1, 2, 3]))));
            let Some(made) = made else { return Err(TestCaseError::fail("描けない")) };
            // 元の番号が両方を決めるなら、先の番号は読まない。
            let (from, to) = match if matches!(source, 12 | 13) { source } else { target } {
                12 => (5, 6),
                13 => (6, 5),
                _ => (source, target),
            };
            let ([.., opacity], [.., held]) = (new.to_le_bytes(), old.to_le_bytes());
            let part = |byte: u8| f64::from(byte) / 255.0;
            for pixel in made.chunks(PIXEL) {
                for (lane, ((got, one), two)) in pixel.iter().zip(new.to_le_bytes()).zip(old.to_le_bytes()).enumerate() {
                    let (one, two) = (part(one), part(two));
                    let values = [one, two, part(opacity), part(held)];
                    let (first, second) = (one * factor(from, values, lane == 3), two * factor(to, values, lane == 3));
                    let expected = [first + second, first - second, second - first, one.min(two), one.max(two)].into_iter().zip(1..).find(|(_, code)| *code == mix).map(|(value, _)| value.clamp(0.0, 1.0));
                    prop_assert!(expected.is_some_and(|expected| (part(*got) - expected).abs() < 1.6 / 255.0), "{lane}: {got} と {expected:?}");
                }
            }
        }

        /// 表に無い番号の混ぜ方は無い。
        #[test]
        fn unknown_blends_are_refused(source in 0..20u32, target in 0..20u32, mix in 0..8u32) {
            let both = [source, target].iter().any(|code| matches!(code, 12 | 13));
            let known = |code: u32| (1..=15).contains(&code);
            let is_known = (both || known(source) && known(target)) && (1..=5).contains(&mix);
            prop_assert_eq!(Blend::eight(BlendCodes { source, target, mix }).is_some(), is_known);
        }

        /// 行列が動かさない頂点は、シェーダーの出力として渡しても同じ画素になる。
        #[test]
        fn shaded_vertices_draw_like_unmoved_ones(corners in prop::collection::vec(corner(), 6), code in 1..=6u32, order in prop::collection::vec(0..6usize, 0..9), [shines, gleams, added]: [bool; 3], old: u32) {
            let (Some(pipeline), Some(shape), Some(layout)) = (pipeline(None, gleams, added), Shape::of(code), Layout::of(if shines { 0xC2 } else { 0x42 })) else {
                return Err(TestCaseError::fail("組めない"));
            };
            let raw: Vec<Vec<u8>> = corners.iter().map(|(place, diffuse, specular)| {
                place.iter().map(|at| at.to_bits()).chain([*diffuse]).chain(shines.then_some(*specular)).flat_map(u32::to_le_bytes).collect()
            }).collect();
            let raw: Vec<&[u8]> = raw.iter().map(Vec::as_slice).collect();
            let made: Vec<Shaded> = corners.iter().map(|([x, y, z], diffuse, specular)| {
                Shaded { position: [*x, *y, *z, 1.0], diffuse: Some(color(*diffuse)), specular: shines.then(|| color(*specular)), ..Shaded::default() }
            }).collect();
            let drawn = painted(old, |to| pipeline.draw(to, layout, shape, (&raw, &order)));
            prop_assert!(drawn.is_some());
            prop_assert_eq!(painted(old, |to| pipeline.draw_shaded(to, shape, (&made, &order))), drawn);
            // 無い頂点を指す番号は描かない。
            prop_assert_eq!(painted(old, |to| pipeline.draw_shaded(to, shape, (&made, &[0, 6]))), None);
        }

        /// 色の表を引く形式は、A8P8 (40) と P8 (41) だけ。
        #[test]
        fn only_palettes_are_indexed(code in prop_oneof![0..128u32, 38..44u32]) {
            prop_assert_eq!(Format::of(code).is_some_and(Format::is_indexed), matches!(code, 40 | 41));
        }

        /// 縮める側の番号が無ければ、拡げる側が何でも一番近いテクセル。異方性は、どちらの側の番号でも選べる。
        #[test]
        fn filters_follow_both_sides(mag in 0..=3u32, min in 0..=3u32, most: u32) {
            let expected = match [mag, min].iter().max() {
                _ if min == 0 => Filter::Point,
                Some(3) => Filter::Anisotropic(most),
                _ if mag == 2 => Filter::Linear,
                _ => Filter::Point,
            };
            prop_assert_eq!(Filter::eight(FilterCodes { mag, min, most }), expected);
        }

        /// 二つの座標の組だけの頂点なら、Direct3D 7 の一頂点のバイト数は形の欄の大きさの和。
        #[test]
        fn strides_are_the_sum_of_the_fields(place in prop::sample::select(vec![2u32, 4]), flags in 0..16u32, sets in 0..=8u32) {
            let fvf = place | flags << 4 | sets << 8;
            prop_assert_eq!(Layout::of(fvf).map(Layout::bytes), Some(fvf_stride(fvf)));
        }

        /// 行列の積は、行と列の内積。
        #[test]
        fn products_are_rows_by_columns(a in any::<[i8; 16]>(), b in any::<[i8; 16]>()) {
            let words = |matrix: [i8; 16]| matrix.map(|value| f32::from(value).to_bits());
            let made = mat_mul(&words(a), &words(b)).map(f32::from_bits);
            for (row, made) in a.chunks(4).zip(made.chunks(4)) {
                for (column, made) in made.iter().enumerate() {
                    let sum = row.iter().zip(b.iter().skip(column).step_by(4)).fold(0.0, |sum, (x, y)| f32::from(*x).mul_add(f32::from(*y), sum));
                    prop_assert_eq!(*made, sum);
                }
            }
            prop_assert_eq!(mat_mul(&words(a), &identity().map(f32::to_bits)).map(f32::from_bits), a.map(f32::from));
        }

        /// シェーダーの出力を受け取れるのは、変換した頂点の形で、書く組が全て在り、座標の数も同じとき。
        #[test]
        fn outputs_need_their_sets(fvf in fvf(ANY), given in prop::array::uniform8(prop::option::of(1..=4u32)), like: bool) {
            // 半分は、形と同じ数の組だけを書く。
            let counts: [Option<u32>; 8] = if like {
                std::array::from_fn(|set| u32::try_from(set).ok().filter(|set| *set < sets(fvf)).and_then(|at| given[set].map(|_| size(fvf, at))))
            } else {
                given
            };
            let fits = (0..).zip(counts).all(|(set, count)| count.is_none_or(|count| set < sets(fvf) && size(fvf, set) == count));
            prop_assert_eq!(Layout::of(fvf).map(|layout| layout.takes_shaded(&counts)), Some(fvf & 0xF == 4 && fits));
        }

        /// 書くのは、形に在って値も在る欄だけ。位置はビューポートへ写し、他の語は変えない。
        #[test]
        fn outputs_are_written_to_their_fields(
            fvf in fvf(PLACED),
            place in any::<[i8; 3]>(),
            w in prop::sample::select(vec![1.0f32, 2.0, 4.0, 8.0]),
            point in prop::option::of(0..64u8),
            [diffuse, specular] in prop::array::uniform2(prop::option::of(any::<u32>())),
            fog in prop::option::of(any::<u8>()),
            coordinates in prop::array::uniform8(prop::option::of(any::<[i8; 4]>())),
            clips: bool,
        ) {
            const OLD: u32 = 0xDEAD_BEEF;
            let Some(layout) = Layout::of(fvf) else { return Err(TestCaseError::fail("形")) };
            let [x, y, z] = place.map(|at| f32::from(at) / 128.0 * w);
            let made = Shaded {
                position: [x, y, z, w],
                size: point.map(f32::from),
                diffuse: diffuse.map(color),
                specular: specular.map(color),
                fog: fog.map(|fog| f32::from(fog) / 255.0),
                coordinates: std::array::from_fn(|set| coordinates[set].map(|value| (u32::try_from(set).map_or(0, |set| size(fvf, set)), value.map(f32::from)))),
            };
            let view = View { x: 10, y: 20, width: 64, height: 32, near: 0.25, far: 0.75 };
            let words = layout.bytes() / 4;
            let mut room = vec![OLD; usize::try_from(words).unwrap_or(0).saturating_add(2)];
            layout.write_shaded(&made, view, clips, &mut room);

            let (head, rest) = room.split_at(4);
            let inside = !clips || (0.0..=w).contains(&z);
            let expected = if inside {
                [10.0 + (x / w + 1.0) * 32.0, 20.0 + (1.0 - y / w) * 16.0 , 0.25 + z / w * 0.5, 1.0 / w]
            } else {
                [f32::midpoint(x, w), f32::midpoint(y, w), z, w]
            };
            let near = head.iter().zip(expected).all(|(got, expected)| (f32::from_bits(*got) - expected).abs() < 1.0e-4);
            prop_assert!(near, "{:?} と {expected:?}", head.iter().map(|word| f32::from_bits(*word)).collect::<Vec<_>>());

            let has = |bit: u32| fvf & bit != 0;
            let gleam = (specular.is_some() || fog.is_some()).then(|| specular.unwrap_or(0) & 0x00FF_FFFF | u32::from(fog.unwrap_or(0)) << 24);
            let mut fields = vec![OLD; if has(0x10) { 3 } else { 0 }];
            for (bit, value) in [(0x20, point.map(|size| f32::from(size).to_bits())), (0x40, diffuse), (0x80, gleam)] {
                fields.extend(has(bit).then(|| value.unwrap_or(OLD)));
            }
            for (set, value) in (0..sets(fvf)).zip(coordinates) {
                let count = usize::try_from(size(fvf, set)).unwrap_or(0);
                fields.extend(value.map_or([OLD; 4], |value| value.map(|part| f32::from(part).to_bits())).into_iter().take(count));
            }
            fields.extend([OLD; 2]);
            prop_assert_eq!(rest, fields);
        }

        /// 画面の位置が遠すぎる頂点は、切り取るなら割らずに、切り取らないなら割って書く。
        #[test]
        fn far_outputs_stay_undivided(x in 1.0e9f32..1.0e12, clips: bool) {
            let Some(layout) = Layout::of(4) else { return Err(TestCaseError::fail("形")) };
            let mut room = [0; 4];
            layout.write_shaded(&Shaded { position: [x, 0.0, 0.5, 1.0], ..Shaded::default() }, whole(), clips, &mut room);
            let rhw = f32::from_bits(room[0]) / x;
            let expected = if clips { 0.5 } else { 4.0 };
            prop_assert!((rhw - expected).abs() < 1.0e-3);
        }

        /// 段の無い変換は、変換した頂点の形で、元の組を全て在る順に収められる先へだけ書ける。世界の行列は、重みの数より一つ多くまで。
        #[test]
        fn processing_needs_room_for_the_sets(from in fvf(ANY), to in fvf(ANY), worlds in 1..5usize, like: bool) {
            let to = if like { from & 0xFFFF_0F00 | 4 | to & 0xF0 } else { to };
            let (Some(layout), Some(wanted)) = (Layout::of(from), Layout::of(to)) else { return Err(TestCaseError::fail("形")) };
            let space = Space { worlds: vec![identity(); worlds], ..plain() };
            let process = Process::new(layout, (space, &[]), whole(), false, 0);
            let weights = match from & 0xF { 6 => 1, 8 => 2, 10 => 3, _ => 0 };
            let blends = from & 0xF == 4 || worlds <= 1usize.saturating_add(weights);
            // D3DFVF の印の桁が元の桁を含めば書ける: 二つ (00) はどこへでも、一つ (11) は一つへだけ。
            let holds = |set: u32| match (size(from, set), size(to, set)) { (2, _) | (_, 1) => true, (own, room) => own == room };
            let expected = to & 0xF == 4 && blends && sets(from) <= sets(to) && (0..sets(from)).all(holds);
            prop_assert_eq!(process.fits(wanted), expected);
        }
    }
}
