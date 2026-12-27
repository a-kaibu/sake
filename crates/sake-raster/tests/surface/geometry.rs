//! 行の幅、塗りつぶし、整数倍の転送、矩形と面の番地。

use super::*;

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// 行の幅は、一行の画素のバイト数以上で、単位の倍数で、単位未満しか余らない。
    #[test]
    fn pitches_round_rows_up_to_the_alignment(width in 1u32..2000, height in 1u32..4, format in format(), align in prop::sample::select(vec![8u32, 128, 256])) {
        let plane = Plane::aligned(Size { width, height }, format, align).unwrap();
        prop_assert_eq!(Plane::surface(Size { width, height }, format), Plane::aligned(Size { width, height }, format, 8));
        let row = width.wrapping_mul(format.bytes());
        prop_assert!(plane.pitch().is_multiple_of(align));
        prop_assert!(plane.pitch() >= row && plane.pitch() < row.wrapping_add(align));
        prop_assert_eq!(plane.bytes(), plane.pitch().wrapping_mul(height));
    }

    /// 塗りつぶしは矩形の中の画素だけを値にし、ほかのバイト (行の余りも) を変えない。
    #[test]
    fn fills_change_only_the_rectangle(
        (plane, rect, before) in (1u32..24, 1u32..12, format()).prop_flat_map(|(w, h, f)| {
            let plane = Plane::surface(Size { width: w, height: h }, f).unwrap();
            (Just(plane), rect_in(w, h), contents(plane))
        }),
        raw: u32,
    ) {
        let mut after = before.clone();
        fill(&mut after, plane, rect, raw).unwrap();
        let value = raw & plane.format().mask();
        for y in 0..plane.height() {
            for x in 0..plane.width() {
                let expected = if inside(rect, x, y) { value } else { plane.get(&before, Point { x, y }).unwrap() };
                prop_assert_eq!(plane.get(&after, Point { x, y }).unwrap(), expected);
            }
        }
        let row = usize::try_from(plane.width().wrapping_mul(plane.format().bytes())).unwrap();
        let pitch = usize::try_from(plane.pitch()).unwrap();
        for (line, (old, new)) in before.chunks(pitch).zip(after.chunks(pitch)).enumerate() {
            prop_assert_eq!(old.get(row..), new.get(row..), "行 {} の余り", line);
        }
    }

    /// 桁を選ぶ塗りは、矩形の中の画素の選んだ桁だけを値にし、ほかのビットとバイトを変えない。
    #[test]
    fn masked_fills_keep_the_other_bits(
        (plane, rect, before) in (1u32..24, 1u32..12, format()).prop_flat_map(|(w, h, f)| {
            let plane = Plane::surface(Size { width: w, height: h }, f).unwrap();
            (Just(plane), rect_in(w, h), contents(plane))
        }),
        (value, mask) in any::<(u32, u32)>(),
    ) {
        let mut after = before.clone();
        fill_masked(&mut after, plane, rect, Masked { value, mask }).unwrap();
        for y in 0..plane.height() {
            for x in 0..plane.width() {
                let old = plane.get(&before, Point { x, y }).unwrap();
                let expected = if inside(rect, x, y) { ((old & !mask) | (value & mask)) & plane.format().mask() } else { old };
                prop_assert_eq!(plane.get(&after, Point { x, y }).unwrap(), expected);
            }
        }
    }

    /// 整数倍の転送は、転送先の各画素を転送元の (左上 + 差 ÷ 倍率) の画素にする。色のキーと
    /// 同じ画素は書かず、矩形の外も変えない。
    #[test]
    fn transfers_repeat_pixels(
        (src_plane, from, source) in (1u32..12, 1u32..8, format()).prop_flat_map(|(w, h, f)| {
            let plane = Plane::surface(Size { width: w, height: h }, f).unwrap();
            (Just(plane), rect_in(w, h), contents(plane))
        }),
        (rx, ry) in (1u32..4, 1u32..4),
        (dx, dy, slack) in (0u32..6, 0u32..6, 0u32..4),
        keyed: bool,
        seed: u64,
    ) {
        let (fw, fh) = (from.width().unwrap(), from.height().unwrap());
        let (tw, th) = (fw.wrapping_mul(rx), fh.wrapping_mul(ry));
        let to = Rect::at(Point { x: dx, y: dy }, Size { width: tw, height: th }).unwrap();
        let dst_plane = Plane::surface(Size { width: dx.wrapping_add(tw).wrapping_add(slack), height: dy.wrapping_add(th).wrapping_add(1) }, src_plane.format()).unwrap();
        let before: Vec<u8> = (0..dst_plane.bytes()).map(|at| seed.rotate_left(at).to_le_bytes()[0] ^ at.to_le_bytes()[0]).collect();
        let (left, top) = (u32::try_from(from.left).unwrap(), u32::try_from(from.top).unwrap());
        let key = keyed.then(|| src_plane.get(&source, Point { x: left, y: top }).unwrap());
        for x in 0..tw {
            for scale in [Scale::Across, Scale::Down, Scale::Floor] {
                prop_assert_eq!(scale_index(scale, Along { from: fw, to: tw }, x), x.checked_div(rx));
            }
        }
        let mut after = before.clone();
        stretch(&mut after, dst_plane, ORIGIN, self::source(&source, src_plane), Transfer { key: key.map(Key::Whole), ..Transfer::plain(from, to) }, None).unwrap();
        for y in 0..dst_plane.height() {
            for x in 0..dst_plane.width() {
                let old = dst_plane.get(&before, Point { x, y }).unwrap();
                let expected = if inside(to, x, y) {
                    let sx = left.wrapping_add(x.wrapping_sub(dx).checked_div(rx).unwrap());
                    let sy = top.wrapping_add(y.wrapping_sub(dy).checked_div(ry).unwrap());
                    let value = src_plane.get(&source, Point { x: sx, y: sy }).unwrap();
                    if key == Some(value) { old } else { value }
                } else {
                    old
                };
                prop_assert_eq!(dst_plane.get(&after, Point { x, y }).unwrap(), expected);
            }
        }
    }

    /// 面に入る部分だけの転送は、矩形の全体へ写した画の同じ部分。画面よりずっと大きい矩形でも、面の外は計算しない。
    #[test]
    fn a_part_of_a_transfer_matches_the_whole(
        (src_plane, from, source) in (1u32..9, 1u32..7, format()).prop_flat_map(|(w, h, f)| {
            let plane = Plane::surface(Size { width: w, height: h }, f).unwrap();
            (Just(plane), rect_in(w, h), contents(plane))
        }),
        (tw, th) in (1u32..24, 1u32..24),
        (left, top) in (-12i32..12, -12i32..12),
        (cx, cy) in (-20i32..20, -20i32..20),
        keyed: bool,
        seed: u64,
    ) {
        let whole = Plane::surface(Size { width: tw, height: th }, src_plane.format()).unwrap();
        let key = keyed.then(|| src_plane.get(&source, Point { x: u32::try_from(from.left).unwrap(), y: u32::try_from(from.top).unwrap() }).unwrap());
        let mut drawn = vec![0u8; usize::try_from(whole.bytes()).unwrap()];
        stretch(&mut drawn, whole, ORIGIN, self::source(&source, src_plane), Transfer::plain(from, whole.bounds()), None).unwrap();
        let face = Plane::surface(Size { width: 7, height: 5 }, src_plane.format()).unwrap();
        let before: Vec<u8> = (0..face.bytes()).map(|at| seed.rotate_left(at).to_le_bytes()[0] ^ at.to_le_bytes()[0]).collect();
        let to = whole.bounds().moved(Point { x: left, y: top }).unwrap();
        let mut after = before.clone();
        stretch(&mut after, face, Point { x: cx, y: cy }, self::source(&source, src_plane), Transfer { key: key.map(Key::Whole), ..Transfer::plain(from, to) }, None).unwrap();
        for y in 0..face.height() {
            for x in 0..face.width() {
                let old = face.get(&before, Point { x, y }).unwrap();
                let (wx, wy) = (i64::from(x).wrapping_add(i64::from(cx)).wrapping_sub(i64::from(left)), i64::from(y).wrapping_add(i64::from(cy)).wrapping_sub(i64::from(top)));
                let found = u32::try_from(wx).ok().zip(u32::try_from(wy).ok()).and_then(|(wx, wy)| whole.get(&drawn, Point { x: wx, y: wy }));
                let expected = found.filter(|value| key != Some(*value)).unwrap_or(old);
                prop_assert_eq!(face.get(&after, Point { x, y }).unwrap(), expected);
            }
        }
        // 32 ビットの全ての座標を覆う矩形: 面の全ての画素が、転送元のどれかの画素になる。
        let vast = Rect { left: i32::MIN, top: i32::MIN, right: i32::MAX, bottom: i32::MAX };
        stretch(&mut after, face, Point { x: cx, y: cy }, self::source(&source, src_plane), Transfer::plain(from, vast), None).unwrap();
        let (across, down) = if src_plane.format() == Format::Rgb24 { (Scale::Floor, Scale::Floor) } else { (Scale::Across, Scale::Down) };
        let across = scale_index(across, Along { from: from.width().unwrap(), to: u32::MAX }, 0x8000_0000u32.wrapping_add_signed(cx)).unwrap();
        let down = scale_index(down, Along { from: from.height().unwrap(), to: u32::MAX }, 0x8000_0000u32.wrapping_add_signed(cy)).unwrap();
        let middle = src_plane.get(&source, Point { x: u32::try_from(from.left).unwrap().wrapping_add(across), y: u32::try_from(from.top).unwrap().wrapping_add(down) }).unwrap();
        prop_assert_eq!(face.get(&after, Point { x: 0, y: 0 }).unwrap(), middle);
        // 転送元の外と空の転送先は何も書かない。
        let kept = after.clone();
        let past = Rect { right: from.right.wrapping_add(100), ..from };
        let empty = Rect { right: to.left, ..to };
        for refused in [Transfer::plain(past, to), Transfer::plain(from, empty)] {
            let done = stretch(&mut after, face, Point { x: cx, y: cy }, self::source(&source, src_plane), refused, None);
            prop_assert_eq!(done, None);
        }
        prop_assert_eq!(after, kept);
    }

    /// 矩形は RECT の 4 語の並びで、幅と高さは正の差だけ、共通部分は両方に入る画素だけ、
    /// 平行移動は四辺を同じだけ動かす。
    #[test]
    fn rectangles_follow_their_corners(words in prop::array::uniform4(-40i32..40), other in prop::array::uniform4(-40i32..40), (dx, dy) in (-50i32..50, -50i32..50)) {
        let mut bytes = [0u8; 16];
        for (part, word) in bytes.chunks_mut(4).zip(words) {
            part.copy_from_slice(&word.to_le_bytes());
        }
        let rect = Rect::from_bytes(bytes);
        prop_assert_eq!((rect.left, rect.top, rect.right, rect.bottom), (words[0], words[1], words[2], words[3]));
        let span = |low: i32, high: i32| u32::try_from(high.wrapping_sub(low)).ok().filter(|size| *size > 0);
        prop_assert_eq!(rect.width(), span(rect.left, rect.right));
        prop_assert_eq!(rect.height(), span(rect.top, rect.bottom));
        let b = Rect { left: other[0], top: other[1], right: other[2], bottom: other[3] };
        let common = rect.overlap(b);
        let mut any = false;
        for y in -45i32..45 {
            for x in -45i32..45 {
                let within = |r: Rect| r.left <= x && x < r.right && r.top <= y && y < r.bottom;
                let both = within(rect) && within(b);
                any |= both;
                prop_assert_eq!(common.is_some_and(within), both);
            }
        }
        prop_assert_eq!(common.is_some(), any);
        let moved = rect.moved(Point { x: dx, y: dy }).unwrap();
        prop_assert_eq!((moved.left, moved.top, moved.right, moved.bottom), (rect.left.wrapping_add(dx), rect.top.wrapping_add(dy), rect.right.wrapping_add(dx), rect.bottom.wrapping_add(dy)));
        let edge = Rect { left: i32::MAX, top: 0, right: i32::MAX, bottom: 0 };
        let holds = edge.moved(Point { x: 1, y: 0 }).is_none();
        prop_assert!(holds);
        if let (Ok(left), Ok(top), Some(w), Some(h)) = (u32::try_from(rect.left), u32::try_from(rect.top), rect.width(), rect.height()) {
            prop_assert_eq!(Rect::at(Point { x: left, y: top }, Size { width: w, height: h }), Some(rect));
        }
        let holds = Rect::at(Point { x: u32::MAX, y: 0 }, Size { width: 1, height: 1 }).is_none();
        prop_assert!(holds);
    }

    /// 面の中の画素はそれぞれ別の位置にあり、書いた値 (形式のビットだけ) を読み戻し、面の外は
    /// 読み書きしない。帯は行の範囲だけの面で、隙間の無い並びの行の幅は一行のバイト数。
    #[test]
    fn planes_address_each_pixel_once(width in 1u32..20, height in 1u32..8, format in format(), raw: u32, (top, bottom) in (0u32..10, 0u32..10)) {
        let plane = Plane::surface(Size { width, height }, format).unwrap();
        prop_assert_eq!(Plane::packed(Size { width, height }, format).unwrap().pitch(), width.wrapping_mul(format.bytes()));
        let holds = Plane::surface(Size { width: 0, height }, format).is_none() && Plane::surface(Size { width, height: 0 }, format).is_none();
        prop_assert!(holds);
        let holds = Plane::surface(Size { width: u32::MAX, height: 2 }, format).is_none();
        prop_assert!(holds);
        prop_assert_eq!((plane.width(), plane.height(), plane.format()), (width, height, format));
        prop_assert!(plane.contains(plane.bounds()));
        let holds = !plane.contains(Rect::at(Point { x: 0, y: 0 }, Size { width: width.wrapping_add(1), height: 1 }).unwrap());
        prop_assert!(holds);
        let mut seen = sake_ordered::BTreeSet::new();
        let mut bytes = vec![0u8; usize::try_from(plane.bytes()).unwrap()];
        for y in 0..height {
            for x in 0..width {
                let at = plane.offset(Point { x, y }).unwrap();
                prop_assert!(at.wrapping_add(format.bytes()) <= plane.bytes());
                prop_assert!(seen.insert(at));
                let before = bytes.clone();
                plane.put(&mut bytes, Point { x, y }, raw).unwrap();
                prop_assert_eq!(plane.get(&bytes, Point { x, y }), Some(raw & format.mask()));
                let changed = before.iter().zip(&bytes).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect::<Vec<_>>();
                prop_assert!(changed.iter().all(|i| u32::try_from(*i).unwrap().wrapping_sub(at) < format.bytes()));
            }
        }
        let before = bytes.clone();
        let holds = plane.put(&mut bytes, Point { x: width, y: 0 }, raw).is_none() && plane.put(&mut bytes, Point { x: 0, y: height }, raw).is_none();
        prop_assert!(holds);
        prop_assert_eq!(&before, &bytes);
        let holds = plane.get(&bytes, Point { x: width, y: 0 }).is_none() && plane.offset(Point { x: 0, y: height }).is_none();
        prop_assert!(holds);
        for y in 0..=height {
            for x in 0..=width {
                let at = y.wrapping_mul(plane.pitch()).wrapping_add(x.wrapping_mul(format.bytes()));
                prop_assert_eq!(plane.corner(Point { x, y }), Some(at));
                let from = raw.checked_add(at);
                prop_assert_eq!(plane.corner_from(raw, Point { x, y }), from);
                let band = plane.band(y..bottom).and_then(|(offset, band)| Some((raw.checked_add(offset)?, band)));
                prop_assert_eq!(plane.band_from(raw, y..bottom), band);
            }
        }
        let holds = plane.corner(Point { x: width.wrapping_add(1), y: 0 }).is_none() && plane.corner(Point { x: 0, y: height.wrapping_add(1) }).is_none();
        prop_assert!(holds);
        prop_assert_eq!(format.mask().count_ones(), format.bytes().wrapping_mul(8));
        match plane.band(top..bottom) {
            Some((at, band)) => {
                prop_assert!(top < bottom && bottom <= height);
                prop_assert_eq!(at, top.wrapping_mul(plane.pitch()));
                prop_assert_eq!((band.width(), band.height(), band.pitch()), (width, bottom.wrapping_sub(top), plane.pitch()));
            }
            None => prop_assert!(top >= bottom || bottom > height),
        }
    }

}
