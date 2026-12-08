//! DirectDraw 7 (guest/ddraw.c と sake::win::ddraw::blit)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/ddraw.golden`) と同じ。
//! - 画素の規則の性質試験: 行の幅は一行のバイト数を 8 の倍数に切り上げた数、塗りつぶしは矩形の
//!   中だけを変える、整数倍の転送は画素を繰り返す単純な模型と同じ、色のキーの画素は書かない。

#[cfg(test)]
mod ddraw {
    use proptest::prelude::*;
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake::win::ddraw::blit::{Format, Plane, Rect, Transfer, copy, fill, has_high_bits, ratio};
    use sake_testkit::{DDRAW, DDRAW_EXIT, DDRAW_GOLDEN};

    #[test]
    fn the_ddraw_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDRAW, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDRAW_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDRAW_GOLDEN));
        assert!(host.stderr().is_empty());
    }

    /// 画素 (x, y) が矩形の中か。
    fn inside(rect: Rect, x: u32, y: u32) -> bool {
        let (x, y) = (i64::from(x), i64::from(y));
        i64::from(rect.left) <= x && x < i64::from(rect.right) && i64::from(rect.top) <= y && y < i64::from(rect.bottom)
    }

    fn format() -> impl Strategy<Value = Format> {
        prop_oneof![Just(Format::Rgb32), Just(Format::Indexed8)]
    }

    /// 面の中の空でない矩形。
    fn rect_in(width: u32, height: u32) -> impl Strategy<Value = Rect> {
        (0..width, 0..height).prop_flat_map(move |(left, top)| {
            (1..=width.wrapping_sub(left), 1..=height.wrapping_sub(top)).prop_map(move |(w, h)| Rect::at(left, top, w, h).unwrap())
        })
    }

    fn contents(plane: Plane) -> impl Strategy<Value = Vec<u8>> {
        prop::collection::vec(any::<u8>(), usize::try_from(plane.bytes()).unwrap())
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

        /// 行の幅は、一行の画素のバイト数以上で、8 の倍数で、8 未満しか余らない。
        #[test]
        fn pitches_round_rows_up_to_eight_bytes(width in 1u32..2000, height in 1u32..4, format in format()) {
            let plane = Plane::surface(width, height, format).unwrap();
            let row = width.wrapping_mul(format.bytes());
            prop_assert!(plane.pitch().is_multiple_of(8));
            prop_assert!(plane.pitch() >= row && plane.pitch() < row.wrapping_add(8));
            prop_assert_eq!(plane.bytes(), plane.pitch().wrapping_mul(height));
        }

        /// 塗りつぶしは矩形の中の画素だけを値にし、ほかのバイト (行の余りも) を変えない。
        #[test]
        fn fills_change_only_the_rectangle(
            (plane, rect, before) in (1u32..24, 1u32..12, format()).prop_flat_map(|(w, h, f)| {
                let plane = Plane::surface(w, h, f).unwrap();
                (Just(plane), rect_in(w, h), contents(plane))
            }),
            raw: u32,
        ) {
            let mut after = before.clone();
            fill(&mut after, plane, rect, raw).unwrap();
            let value = raw & plane.format().mask();
            for y in 0..plane.height() {
                for x in 0..plane.width() {
                    let expected = if inside(rect, x, y) { value } else { plane.get(&before, x, y).unwrap() };
                    prop_assert_eq!(plane.get(&after, x, y).unwrap(), expected);
                }
            }
            let row = usize::try_from(plane.width().wrapping_mul(plane.format().bytes())).unwrap();
            let pitch = usize::try_from(plane.pitch()).unwrap();
            for (line, (old, new)) in before.chunks(pitch).zip(after.chunks(pitch)).enumerate() {
                prop_assert_eq!(old.get(row..), new.get(row..), "行 {} の余り", line);
            }
        }

        /// 整数倍の転送は、転送先の各画素を転送元の (左上 + 差 ÷ 倍率) の画素にする。色のキーと
        /// 同じ画素は書かず、矩形の外も変えない。
        #[test]
        fn transfers_repeat_pixels(
            (src_plane, from, source) in (1u32..12, 1u32..8, format()).prop_flat_map(|(w, h, f)| {
                let plane = Plane::surface(w, h, f).unwrap();
                (Just(plane), rect_in(w, h), contents(plane))
            }),
            (rx, ry) in (1u32..4, 1u32..4),
            (dx, dy, slack) in (0u32..6, 0u32..6, 0u32..4),
            keyed: bool,
            seed: u64,
        ) {
            let (fw, fh) = (from.width().unwrap(), from.height().unwrap());
            let (tw, th) = (fw.wrapping_mul(rx), fh.wrapping_mul(ry));
            let to = Rect::at(dx, dy, tw, th).unwrap();
            let dst_plane = Plane::surface(dx.wrapping_add(tw).wrapping_add(slack), dy.wrapping_add(th).wrapping_add(1), src_plane.format()).unwrap();
            let before: Vec<u8> = (0..dst_plane.bytes()).map(|at| seed.rotate_left(at).to_le_bytes()[0] ^ at.to_le_bytes()[0]).collect();
            let (left, top) = (u32::try_from(from.left).unwrap(), u32::try_from(from.top).unwrap());
            let key = keyed.then(|| src_plane.get(&source, left, top).unwrap());
            prop_assert_eq!(ratio(fw, tw), Some(rx));
            let mut after = before.clone();
            copy(&mut after, dst_plane, &source, src_plane, Transfer { from, to, key }, None).unwrap();
            for y in 0..dst_plane.height() {
                for x in 0..dst_plane.width() {
                    let old = dst_plane.get(&before, x, y).unwrap();
                    let expected = if inside(to, x, y) {
                        let sx = left.wrapping_add(x.wrapping_sub(dx).checked_div(rx).unwrap());
                        let sy = top.wrapping_add(y.wrapping_sub(dy).checked_div(ry).unwrap());
                        let value = src_plane.get(&source, sx, sy).unwrap();
                        if key == Some(value) { old } else { value }
                    } else {
                        old
                    };
                    prop_assert_eq!(dst_plane.get(&after, x, y).unwrap(), expected);
                }
            }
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
            let common = rect.intersect(b);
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
            let moved = rect.moved(dx, dy).unwrap();
            prop_assert_eq!((moved.left, moved.top, moved.right, moved.bottom), (rect.left.wrapping_add(dx), rect.top.wrapping_add(dy), rect.right.wrapping_add(dx), rect.bottom.wrapping_add(dy)));
            let edge = Rect { left: i32::MAX, top: 0, right: i32::MAX, bottom: 0 };
            prop_assert!(edge.moved(1, 0).is_none());
            if let (Ok(left), Ok(top), Some(w), Some(h)) = (u32::try_from(rect.left), u32::try_from(rect.top), rect.width(), rect.height()) {
                prop_assert_eq!(Rect::at(left, top, w, h), Some(rect));
            }
            prop_assert!(Rect::at(u32::MAX, 0, 1, 1).is_none());
        }

        /// 面の中の画素はそれぞれ別の位置にあり、書いた値 (形式のビットだけ) を読み戻し、面の外は
        /// 読み書きしない。帯は行の範囲だけの面で、隙間の無い並びの行の幅は一行のバイト数。
        #[test]
        fn planes_address_each_pixel_once(width in 1u32..20, height in 1u32..8, format in format(), raw: u32, (top, bottom) in (0u32..10, 0u32..10)) {
            let plane = Plane::surface(width, height, format).unwrap();
            prop_assert_eq!(Plane::packed(width, height, format).unwrap().pitch(), width.wrapping_mul(format.bytes()));
            prop_assert!(Plane::surface(0, height, format).is_none() && Plane::surface(width, 0, format).is_none());
            prop_assert!(Plane::surface(u32::MAX, 2, format).is_none());
            prop_assert_eq!((plane.width(), plane.height(), plane.format()), (width, height, format));
            prop_assert!(plane.contains(plane.bounds()));
            prop_assert!(!plane.contains(Rect::at(0, 0, width.wrapping_add(1), 1).unwrap()));
            let mut seen = std::collections::BTreeSet::new();
            let mut bytes = vec![0u8; usize::try_from(plane.bytes()).unwrap()];
            for y in 0..height {
                for x in 0..width {
                    let at = plane.offset(x, y).unwrap();
                    prop_assert!(at.wrapping_add(format.bytes()) <= plane.bytes());
                    prop_assert!(seen.insert(at));
                    let before = bytes.clone();
                    plane.put(&mut bytes, x, y, raw).unwrap();
                    prop_assert_eq!(plane.get(&bytes, x, y), Some(raw & format.mask()));
                    let changed = before.iter().zip(&bytes).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect::<Vec<_>>();
                    prop_assert!(changed.iter().all(|i| u32::try_from(*i).unwrap().wrapping_sub(at) < format.bytes()));
                }
            }
            let before = bytes.clone();
            prop_assert!(plane.put(&mut bytes, width, 0, raw).is_none() && plane.put(&mut bytes, 0, height, raw).is_none());
            prop_assert_eq!(&before, &bytes);
            prop_assert!(plane.get(&bytes, width, 0).is_none() && plane.offset(0, height).is_none());
            match plane.band(top, bottom) {
                Some((at, band)) => {
                    prop_assert!(top < bottom && bottom <= height);
                    prop_assert_eq!(at, top.wrapping_mul(plane.pitch()));
                    prop_assert_eq!((band.width(), band.height(), band.pitch()), (width, bottom.wrapping_sub(top), plane.pitch()));
                }
                None => prop_assert!(top >= bottom || bottom > height),
            }
        }

        /// 上の 8 ビットを調べるのは 32 ビットの面だけで、矩形の中のどれかの画素が持てば真。
        #[test]
        fn high_bits_are_found_only_in_the_rectangle((plane, rect, bytes) in (1u32..10, 1u32..6, format()).prop_flat_map(|(w, h, f)| {
            let plane = Plane::surface(w, h, f).unwrap();
            (Just(plane), rect_in(w, h), contents(plane))
        })) {
            let mut expected = false;
            for y in 0..plane.height() {
                for x in 0..plane.width() {
                    expected |= plane.format() == Format::Rgb32 && inside(rect, x, y) && plane.get(&bytes, x, y).unwrap() >> 24 != 0;
                }
            }
            prop_assert_eq!(has_high_bits(&bytes, plane, rect), expected);
            let negative = Rect { left: -1, top: 0, right: 1, bottom: 1 };
            prop_assert!(has_high_bits(&bytes, plane, negative));
        }

        /// 整数倍でない大きさ、形式の違う面、面の外の矩形は転送しない。
        #[test]
        fn transfers_refuse_what_they_cannot_do(w in 2u32..10, h in 1u32..6) {
            let a = Plane::surface(w, h, Format::Rgb32).unwrap();
            let b = Plane::surface(w.wrapping_mul(2).wrapping_add(1), h, Format::Rgb32).unwrap();
            let c = Plane::surface(w, h, Format::Indexed8).unwrap();
            let src = vec![0u8; usize::try_from(a.bytes()).unwrap()];
            let mut dst = vec![0u8; usize::try_from(b.bytes()).unwrap()];
            let from = a.bounds();
            let uneven = Transfer { from, to: Rect::at(0, 0, w.wrapping_add(1), h).unwrap(), key: None };
            prop_assert!(copy(&mut dst, b, &src, a, uneven, None).is_none());
            let outside = Transfer { from, to: Rect::at(w.wrapping_add(2), 0, w, h).unwrap(), key: None };
            prop_assert!(copy(&mut dst, b, &src, a, outside, None).is_none());
            let mut small = vec![0u8; usize::try_from(c.bytes()).unwrap()];
            let crossed = Transfer { from, to: c.bounds(), key: None };
            prop_assert!(copy(&mut small, c, &src, a, crossed, None).is_none());
            prop_assert!(ratio(w, w.wrapping_mul(2).wrapping_add(1)).is_none());
        }
    }
}
