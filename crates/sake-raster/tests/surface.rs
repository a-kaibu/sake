//! 面の画素の規則の性質: 行の幅は一行のバイト数を 8 の倍数に切り上げた数、塗りつぶしは矩形の中だけを変える、整数倍の転送は画素を繰り返す
//! 単純な模型と同じ、色のキーの画素は書かない、拡大・縮小・鏡映・クリップ・同じ面の中の転送と、表示装置の変換・キーは、画素を一つずつ決める模型と同じ。

#[cfg(test)]
mod surface {
    use proptest::prelude::*;
    use sake_raster::geom::{Point, Size};
    use sake_raster::surface::blit::{Along, Means, Mirror, Scale, Source, Transfer, Within, clear_high_bits, copy_units, fill, scale_index, stretch, within};
    use sake_raster::surface::plane::{Cell, Format, Plane, Rect, Unit};
    use sake_raster::surface::tint::{Key, Tint};

    /// 画素 (x, y) が矩形の中か。
    fn inside(rect: Rect, x: u32, y: u32) -> bool {
        let (x, y) = (i64::from(x), i64::from(y));
        i64::from(rect.left) <= x && x < i64::from(rect.right) && i64::from(rect.top) <= y && y < i64::from(rect.bottom)
    }

    fn format() -> impl Strategy<Value = Format> {
        prop::sample::select(Format::COLORS.to_vec())
    }

    /// 前に何も無い転送元。
    fn source(bytes: &[u8], plane: Plane) -> Source<'_> {
        Source { bytes, plane, lead: [0; 3] }
    }

    const ORIGIN: Point<i32> = Point { x: 0, y: 0 };

    /// 転送の模型: 転送先の画素 (x, y) が受け取る転送元の値。書かなければ `None`。
    /// 番号の式は kikizake の src/model/ddraw.rs の形 (誤差の始まり e と、(e + i×元) ÷ 先)。
    fn modelled(source: &Source<'_>, transfer: &Transfer, x: i32, y: i32) -> Option<u32> {
        let Transfer { from, to, key, mirror, within, means, tint } = *transfer;
        assert_eq!((means, tint), (Means::Processor, None), "CPU の転送の模型");
        let index = |at: i32, start: i32, end: i32, size: i32, flip: bool, wide: bool| -> i32 {
            let span = end.wrapping_sub(start);
            let i = if flip { end.wrapping_sub(1).wrapping_sub(at) } else { at.wrapping_sub(start) };
            let floor = source.plane.format() == Format::Rgb24 || mirror.across || mirror.down || within.floor;
            let error = if size == span || floor {
                0
            } else if size < span {
                size.wrapping_sub(i32::from(wide)).div_euclid(2)
            } else {
                size.div_euclid(span).div_euclid(2).wrapping_mul(span).wrapping_add(span.div_euclid(2))
            };
            error.wrapping_add(i.wrapping_mul(size)).div_euclid(span).min(size.wrapping_sub(1))
        };
        if y < to.top || y >= to.bottom || x >= to.right {
            return None;
        }
        let sy = from.top.wrapping_add(index(y, to.top, to.bottom, from.bottom.wrapping_sub(from.top), mirror.down, false));
        if x < to.left {
            if to.left.wrapping_sub(x) > i32::from(within.extra) {
                return None;
            }
            // 左の余分な画素: 動かす前の番地のバイト。
            let at = i64::from(sy).wrapping_mul(i64::from(source.plane.pitch())).wrapping_add(i64::from(from.left)).wrapping_sub(i64::from(to.left.wrapping_sub(x)));
            let byte = match usize::try_from(at) {
                Ok(at) => source.bytes[at],
                Err(_) => source.lead[usize::try_from(at.wrapping_add(3)).unwrap()],
            };
            return Some(u32::from(byte));
        }
        let sx = from.left.wrapping_add(index(x, to.left, to.right, from.right.wrapping_sub(from.left), mirror.across, true));
        source.plane.get(source.bytes, Point { x: u32::try_from(sx).unwrap(), y: u32::try_from(sy).unwrap() }).filter(|value| key != Some(Key::Whole(*value)))
    }

    /// 表示装置の変換する、色表でない形式。
    fn colored() -> impl Strategy<Value = Format> {
        prop::sample::select(vec![Format::Rgb32, Format::Argb32, Format::Rgb555, Format::Rgb565, Format::Argb1555, Format::Argb4444])
    }

    /// 形式の赤・緑・青・α の、ビットの数と位置。
    fn fields(format: Format) -> [(u32, u32); 4] {
        match format {
            Format::Rgb32 => [(8, 16), (8, 8), (8, 0), (0, 24)],
            Format::Argb32 => [(8, 16), (8, 8), (8, 0), (8, 24)],
            Format::Rgb555 => [(5, 10), (5, 5), (5, 0), (0, 15)],
            Format::Rgb565 => [(5, 11), (6, 5), (5, 0), (0, 16)],
            Format::Argb1555 => [(5, 10), (5, 5), (5, 0), (1, 15)],
            Format::Argb4444 => [(4, 8), (4, 4), (4, 0), (4, 12)],
            Format::Rgb24 | Format::Indexed8 | Format::Raw(_) => panic!("色のある形式だけ"),
        }
    }

    /// 画素の値の四つの色を 8 ビットに広げた値。広げ方は、色のビットの並びを繰り返した文字列の上の 8 桁。無い色は `None`。
    fn unpacked(format: Format, raw: u32) -> [Option<u32>; 4] {
        fields(format).map(|(bits, shift)| {
            let digits: String = (0..bits).rev().map(|bit| if raw >> shift >> bit & 1 == 1 { '1' } else { '0' }).collect();
            (bits > 0).then(|| u32::from_str_radix(&digits.chars().cycle().take(8).collect::<String>(), 2).unwrap())
        })
    }

    /// 8 ビットの四つの色の、上のビットだけを残した画素の値。
    fn packed(format: Format, colors: [Option<u32>; 4]) -> u32 {
        fields(format).into_iter().zip(colors).fold(0, |raw, ((bits, shift), color)| {
            if bits == 0 { raw } else { raw | color.unwrap() >> 8u32.wrapping_sub(bits) << shift }
        })
    }

    fn pixel(plane: &Plane, bytes: &[u8], x: u32, y: u32) -> u32 {
        plane.get(bytes, Point { x, y }).unwrap()
    }

    /// 表示装置の写像: 転送先の画素の中心を、拡大なら端の画素の中心から中心まで、縮小なら端から端までの直線で戻した画素。
    /// 二つの画素の境に当たれば、`late` か歩みが整数なら後の画素、さもなければ前の画素。
    fn reached(from: u32, to: u32, i: u32, late: bool) -> u32 {
        let (rise, run) = if from < to { (from.wrapping_sub(1), to.wrapping_sub(1)) } else { (from, to) };
        let whole = |k: u32| i.wrapping_mul(2).wrapping_add(1).wrapping_mul(rise).cmp(&k.wrapping_mul(run).wrapping_mul(2));
        // 位置を超えない一番大きい境。
        let at = (0..=from).rev().find(|k| whole(*k).is_ge()).unwrap();
        let on_edge = whole(at).is_eq() && !late && from != to && !rise.is_multiple_of(run);
        at.wrapping_sub(u32::from(on_edge)).min(from.wrapping_sub(1))
    }

    /// 面の中の空でない矩形。
    fn rect_in(width: u32, height: u32) -> impl Strategy<Value = Rect> {
        (0..width, 0..height).prop_flat_map(move |(left, top)| {
            (1..=width.wrapping_sub(left), 1..=height.wrapping_sub(top)).prop_map(move |(w, h)| Rect::at(Point { x: left, y: top }, Size { width: w, height: h }).unwrap())
        })
    }

    fn contents(plane: Plane) -> impl Strategy<Value = Vec<u8>> {
        prop::collection::vec(any::<u8>(), usize::try_from(plane.bytes()).unwrap())
    }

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
            let (width, height) = from.size();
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
            let trailing = format == Format::Indexed8 && plain && overlapping && !stretched && from.right.rem_euclid(4) == 0 && from.size().0 >= 4 && dx > 0 && dy <= 0;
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

    /// 面の全ての形式。
    fn any_format() -> impl Strategy<Value = Format> {
        const CELLS: [Cell; 11] = [Cell::Bits1, Cell::Bits2, Cell::Bits4, Cell::Bits8, Cell::Bits16, Cell::Bits24, Cell::Bits32, Cell::Pair, Cell::Planar, Cell::Block8, Cell::Block16];
        prop::sample::select(Format::COLORS.into_iter().chain(CELLS.map(Format::Raw)).collect::<Vec<_>>())
    }

    /// 形式 `format` の、単位を `[左, 上, 幅, 高さ]` だけ取る矩形。
    fn units(format: Format, [left, top, wide, tall]: [u8; 4], nudge: i32) -> Rect {
        let Unit { width, height, .. } = format.unit();
        let across = |at: u8| i32::try_from(width).unwrap_or(0).wrapping_mul(at.into());
        let down = |at: u8| i32::try_from(height).unwrap_or(0).wrapping_mul(at.into());
        Rect { left: across(left), top: down(top), right: across(left).wrapping_add(across(wide)), bottom: down(top).wrapping_add(down(tall)).wrapping_add(nudge) }
    }

    proptest! {
        /// 画素が一つずつ並ぶ形式は、二つ以上の画素の行と列が、画素の大きさの倍数と行の数そのままになる形式。
        #[test]
        fn flat_formats_lay_out_single_pixels(format in any_format(), width in 2..64u32, height in 2..64u32) {
            let single = format.row(width) == width.checked_mul(format.bytes()) && format.rows(height) == Some(height);
            prop_assert_eq!(format.is_flat(), single);
        }

        /// 変換しない転送は、単位ごとのバイトをそのまま写し、他のバイトは変えない。
        #[test]
        fn units_are_copied_as_bytes(format in any_format(), [across, down, column, row] in prop::array::uniform4(0..4u8), [wide, tall] in [1..4u8, 1..4u8], seed: u8) {
            let Unit { width, height, bytes } = format.unit();
            let (source, plane) = (Plane::surface(Size { width: width.wrapping_mul(7), height: height.wrapping_mul(7) }, format), Plane::surface(Size { width: width.wrapping_mul(9), height: height.wrapping_mul(8) }, format));
            let (Some(source), Some(plane)) = (source, plane) else { return Err(TestCaseError::fail("面")) };
            let length = |plane: Plane| usize::try_from(plane.bytes()).unwrap_or(0);
            let src: Vec<u8> = (0..length(source)).map(|at| at.wrapping_mul(7).to_le_bytes()[0] ^ seed).collect();
            let old: Vec<u8> = (0..length(plane)).map(|at| at.wrapping_mul(13).to_le_bytes()[0]).collect();
            let (from, to) = (units(format, [across, down, wide, tall], 0), units(format, [column, row, wide, tall], 0));
            let mut dst = old.clone();
            prop_assert_eq!(copy_units(&mut dst, plane, to, &src, source, from), Some(()));
            let unit = |plane: Plane, x: u8, y: u8| {
                let start = plane.offset(Point { x: width.wrapping_mul(x.into()), y: height.wrapping_mul(y.into()) }).and_then(|at| usize::try_from(at).ok()).unwrap_or(usize::MAX);
                start..start.saturating_add(usize::try_from(bytes).unwrap_or(0))
            };
            let mut expected = old;
            for y in 0..tall {
                for x in 0..wide {
                    expected[unit(plane, column.wrapping_add(x), row.wrapping_add(y))].copy_from_slice(&src[unit(source, across.wrapping_add(x), down.wrapping_add(y))]);
                }
            }
            prop_assert!(dst == expected);
        }

        /// 大きさか形式が違うか、面の外か、単位の途中の矩形は写さず、転送先も変えない。
        #[test]
        fn partial_units_are_refused(format in any_format(), other in any_format(), case in 0..8u8) {
            let Unit { width, height, .. } = format.unit();
            let Some(plane) = Plane::surface(Size { width: width.wrapping_mul(4), height: height.wrapping_mul(4) }, format) else { return Err(TestCaseError::fail("面")) };
            let whole = units(format, [0, 0, 2, 2], 0);
            let source = if case == 0 { Plane::surface(Size { width: 64, height: 64 }, other).unwrap_or(plane) } else { plane };
            let length = |plane: Plane| usize::try_from(plane.bytes()).unwrap_or(0);
            let (src, mut dst) = (vec![1; length(source)], vec![0; length(plane)]);
            let half = Rect { left: 1, right: whole.right.wrapping_add(1), ..whole };
            let low = Rect { top: 1, bottom: whole.bottom.wrapping_add(1), ..whole };
            let (to, from) = match case {
                1 => (whole, units(format, [0, 0, 2, 1], 0)),
                2 => (units(format, [3, 0, 2, 2], 0), whole),
                3 => (whole, units(format, [0, 3, 2, 2], 0)),
                4 => (half, whole),
                5 => (whole, half),
                6 => (low, whole),
                7 => (whole, low),
                _ => (whole, whole),
            };
            let refused = match case {
                0 => format != other,
                1..=3 => true,
                4 | 5 => width > 1,
                _ => height > 1,
            };
            prop_assert_eq!(copy_units(&mut dst, plane, to, &src, source, from).is_none(), refused);
            prop_assert!(!refused || dst.iter().all(|byte| *byte == 0));
        }
    }

    #[test]
    fn pixels_beyond_the_right_edge_are_the_next_row() {
        // 幅 3 の 16 ビットの面は一行 8 バイト (1 画素ぶんの余白がある)。右の端の先は、余白と次の行へ続く。
        let Some(plane) = Plane::surface(Size { width: 3, height: 2 }, Format::Rgb565) else { panic!("面を作れる") };
        let mut bytes = vec![0; 16];
        assert_eq!(plane.put_beyond_right(&mut bytes, [4, 0], 0x1234), Some(()));
        assert_eq!(plane.get(&bytes, Point { x: 0, y: 1 }), Some(0x1234));
        assert_eq!(plane.beyond_right(&bytes, [4, 0]), Some(0x1234));
        assert_eq!(plane.beyond_right(&bytes, [8, 0]), None);
        assert_eq!(plane.put_beyond_right(&mut bytes, [8, 0], 1), None);
    }
}
