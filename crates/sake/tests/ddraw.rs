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
    use sake::win::ddraw::blit::{Format, Plane, Rect, Transfer, copy, fill, ratio};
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
            copy(&mut after, dst_plane, &source, src_plane, Transfer { from, to, key }).unwrap();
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
            prop_assert!(copy(&mut dst, b, &src, a, uneven).is_none());
            let outside = Transfer { from, to: Rect::at(w.wrapping_add(2), 0, w, h).unwrap(), key: None };
            prop_assert!(copy(&mut dst, b, &src, a, outside).is_none());
            let mut small = vec![0u8; usize::try_from(c.bytes()).unwrap()];
            let crossed = Transfer { from, to: c.bounds(), key: None };
            prop_assert!(copy(&mut small, c, &src, a, crossed).is_none());
            prop_assert!(ratio(w, w.wrapping_mul(2).wrapping_add(1)).is_none());
        }
    }
}
