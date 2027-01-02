//! 拡大・縮小と、同じ面の中の転送と、拒む転送。

use super::*;

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// 表示装置の転送は、画素を一つずつ決める模型と同じ: 形式の変換・拡大・縮小・キーの全ての組で、転送先の面の全てのバイトが合う。
    #[test]
    fn device_transfers_follow_the_pixel_model(
        (from_format, onto) in (colored(), colored()),
        (width, height, tw, th) in (1u32..9, 1u32..5, 1u32..20, 1u32..9),
        late: bool,
        low in prop::option::of(any::<u32>()),
        (pick, seed) in any::<(prop::sample::Index, u64)>(),
    ) {
        let noise = |plane: Plane, turn: u32| (0..plane.bytes()).map(|at| seed.rotate_left(at.wrapping_mul(turn)).to_le_bytes()[0] ^ at.to_le_bytes()[0]).collect::<Vec<u8>>();
        let plane = Plane::surface(Size { width, height }, from_format).unwrap();
        let bytes = noise(plane, 7);
        // キーは、転送元のどれかの画素の色か、ただの値。
        let picked = pixel(&plane, &bytes, u32::try_from(pick.index(usize::try_from(width).unwrap())).unwrap(), 0);
        let read = if onto.bytes() == 4 { Format::Rgb32 } else { Format::Rgb565 };
        let low = low.map(|low| if low % 2 == 0 { low } else { packed(read, unpacked(from_format, picked)) });
        let means = if late { Means::DeviceAlpha } else { Means::Device };
        let tint = Tint::new(from_format, onto).unwrap();
        let key = low.map(|low| Key::device(from_format, onto, low).unwrap());
        let face = Plane::surface(Size { width: tw, height: th }, onto).unwrap();
        let before = noise(face, 3);
        let mut expected = before.clone();
        for y in 0..th {
            for x in 0..tw {
                let raw = pixel(&plane, &bytes, reached(width, tw, x, late), reached(height, th, y, late));
                let [red, green, blue, alpha] = unpacked(from_format, raw);
                let seen = low.map(|low| unpacked(read, low)).is_some_and(|key| key[..3] == [red, green, blue]);
                if low.is_some() && (seen || alpha == Some(0)) {
                    continue;
                }
                // α の無い転送元の α は全て立つ。X1R5G5B5 から A1R5G5B5 だけは 0。
                let alpha = alpha.or(Some(if (from_format, onto) == (Format::Rgb555, Format::Argb1555) { 0 } else { 255 }));
                face.put(&mut expected, Point { x, y }, packed(onto, [red, green, blue, alpha])).unwrap();
            }
        }
        let mut after = before;
        let transfer = Transfer { key, means, tint: Some(tint), ..Transfer::plain(plane.bounds(), face.bounds()) };
        stretch(&mut after, face, ORIGIN, source(&bytes, plane), transfer, None).unwrap();
        prop_assert_eq!(after, expected);
    }

    /// 転送は、画素を一つずつ決める模型と同じ: 拡大・縮小・鏡映・色のキー・クリップの矩形・同じ面の中の違いの全ての組で、
    /// 転送先の面の全てのバイトが合う。
    #[test]
    fn transfers_follow_the_pixel_model(
        (src_plane, from, bytes) in (1u32..12, 1u32..7, format()).prop_flat_map(|(w, h, f)| {
            let plane = Plane::surface(Size { width: w, height: h }, f).unwrap();
            (Just(plane), rect_in(w, h), contents(plane))
        }),
        (left, top, tw, th) in (-6i32..10, -6i32..8, 1i32..20, 1i32..14),
        (across, down, keyed, floor) in any::<(bool, bool, bool, bool)>(),
        (same, extra) in (any::<bool>(), 0u8..4),
        clip in prop::option::of(prop::collection::vec((-4i32..12, -4i32..9, -2i32..9, -2i32..7), 0..4)),
        lead: [u8; 3],
        seed: u64,
    ) {
        let sake_geom::Size { width, height } = from.size();
        let same = same || extra > 0 && src_plane.format() == Format::Indexed8;
        let to = if same { Rect { left, top, right: left.wrapping_add_unsigned(width), bottom: top.wrapping_add_unsigned(height) } } else { Rect { left, top, right: left.wrapping_add(tw), bottom: top.wrapping_add(th) } };
        // 左の余分な画素は、8 ビットの等倍の、キーも鏡映も無い転送にだけある。
        let extra = if same && src_plane.format() == Format::Indexed8 { extra } else { 0 };
        let (across, down, keyed) = if extra > 0 { (false, false, false) } else { (across, down, keyed) };
        let key = keyed.then(|| src_plane.get(&bytes, Point { x: u32::try_from(from.left).unwrap(), y: u32::try_from(from.top).unwrap() }).unwrap());
        let transfer = Transfer { key: key.map(Key::Whole), mirror: Mirror { across, down }, within: Within { extra, floor }, ..Transfer::plain(from, to) };
        let source = Source { bytes: &bytes, plane: src_plane, lead };
        let clip: Option<Vec<Rect>> = clip.map(|rects| rects.into_iter().map(|(left, top, w, h)| Rect { left, top, right: left.wrapping_add(w), bottom: top.wrapping_add(h) }).collect());
        let plane = Plane::surface(Size { width: 9, height: 6 }, src_plane.format()).unwrap();
        let before: Vec<u8> = (0..plane.bytes()).map(|at| seed.rotate_left(at).to_le_bytes()[0] ^ at.to_le_bytes()[0]).collect();
        let mut expected = before.clone();
        for (y, row) in (0i32..6).zip(0u32..) {
            for (x, column) in (0i32..9).zip(0u32..) {
                let shown = clip.as_ref().is_none_or(|rects| rects.iter().any(|r| r.left <= x && x < r.right && r.top <= y && y < r.bottom));
                if let Some(value) = modelled(&source, &transfer, x, y).filter(|_| shown) {
                    plane.put(&mut expected, Point { x: column, y: row }, value).unwrap();
                }
            }
        }
        let mut after = before;
        stretch(&mut after, plane, ORIGIN, source, transfer, clip.as_deref()).unwrap();
        prop_assert_eq!(after, expected);
    }

    /// 同じ面の中の違いは、8 ビットの右への重なる転送の余分な画素と、重なる拡大と縮小だけ (kikizake dd8 の overlap8align)。
    #[test]
    fn overlaps_change_only_what_windows_changes(from in rect_in(24, 12), (dx, dy) in (-8i32..9, -4i32..5), (gw, gh) in (0i32..3, 0i32..3), format in format(), plain: bool) {
        let moved = from.moved(Point { x: dx, y: dy }).unwrap();
        let to = Rect { right: moved.right.wrapping_add(gw), bottom: moved.bottom.wrapping_add(gh), ..moved };
        let overlapping = (0..24).any(|x| (0..12).any(|y| from.contains(Point { x, y }) && to.contains(Point { x, y })));
        let stretched = gw > 0 || gh > 0;
        let trailing = format == Format::Indexed8 && plain && overlapping && !stretched && from.right.rem_euclid(4) == 0 && from.size().width >= 4 && dx > 0 && dy <= 0;
        let extra = if trailing { u8::try_from(dx.rem_euclid(4)).unwrap() } else { 0 };
        prop_assert_eq!(within(format, from, to, plain), Within { extra, floor: overlapping && stretched });
    }

    /// 上の 8 ビットを消すのは矩形の中の画素だけ。
    #[test]
    fn high_bits_are_cleared_only_in_the_rectangle((plane, rect, bytes) in (1u32..10, 1u32..6).prop_flat_map(|(w, h)| {
        let plane = Plane::surface(Size { width: w, height: h }, Format::Rgb32).unwrap();
        (Just(plane), rect_in(w, h), contents(plane))
    })) {
        let mut cleared = bytes.clone();
        clear_high_bits(&mut cleared, plane, rect).unwrap();
        for y in 0..plane.height() {
            for x in 0..plane.width() {
                let old = plane.get(&bytes, Point { x, y }).unwrap();
                let new = if inside(rect, x, y) { old & 0x00FF_FFFF } else { old };
                prop_assert_eq!(plane.get(&cleared, Point { x, y }).unwrap(), new);
            }
        }
        let negative = Rect { left: -1, top: 0, right: 1, bottom: 1 };
        prop_assert!(clear_high_bits(&mut cleared, plane, negative).is_none());
    }

    /// 形式の違う面、面の外の矩形は転送しない。大きさの 0 は写像を決めない。
    #[test]
    fn transfers_refuse_what_they_cannot_do(w in 2u32..10, h in 1u32..6) {
        let a = Plane::surface(Size { width: w, height: h }, Format::Rgb32).unwrap();
        let b = Plane::surface(Size { width: w.wrapping_mul(2).wrapping_add(1), height: h }, Format::Rgb32).unwrap();
        let c = Plane::surface(Size { width: w, height: h }, Format::Indexed8).unwrap();
        let src = vec![0u8; usize::try_from(a.bytes()).unwrap()];
        let mut dst = vec![0u8; usize::try_from(b.bytes()).unwrap()];
        let from = a.bounds();
        let outside = Transfer::plain(Rect::at(Point { x: 1, y: 0 }, Size { width: w, height: h }).unwrap(), b.bounds());
        prop_assert!(stretch(&mut dst, b, ORIGIN, source(&src, a), outside, None).is_none());
        let negative = fill(&mut dst, b, Rect { left: -1, ..from }, 0);
        prop_assert_eq!(negative, None);
        prop_assert!(fill(&mut dst[..1], b, b.bounds(), 0).is_none());
        let mut small = vec![0u8; usize::try_from(c.bytes()).unwrap()];
        prop_assert!(stretch(&mut small, c, ORIGIN, source(&src, a), Transfer::plain(from, c.bounds()), None).is_none());
        for scale in [Scale::Across, Scale::Down, Scale::Floor] {
            for (from, to, index) in [(0, w, 0), (w, 0, 0), (w, h, h)] {
                prop_assert_eq!(scale_index(scale, Along { from, to }, index), None);
            }
        }
    }
}
