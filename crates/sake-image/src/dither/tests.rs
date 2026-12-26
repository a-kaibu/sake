//! ディザとしきい値のある変換の試験。

use super::Run;
use super::pattern::Pattern;
use super::{Converting, Dither, Errors, Order, clear_below};
use crate::file::tests::bytes as hex;
use crate::{Depth, Format, Palette, Predefined, Refused};

/// ディザ `dither` の、`from` から `to` への変換。
fn converting(from: Format, to: Format, target: Option<&Palette>, dither: u32) -> Result<Converting, Refused> {
    Converting::new(Order { from, source: None, to, target, dither: Dither::of(dither).unwrap(), clear: 0 })
}

/// 幅 16 の bgra32 の絵 `picture` の、列 `x`・行 `y` からの矩形を写す。
fn copied(converting: &Converting, errors: &mut Errors, picture: &[u8], [x, y, width, height]: [u32; 4]) -> Vec<u8> {
    let part = |x: u32, y: u32| {
        let row = picture.chunks(64).nth(usize::try_from(y).unwrap()).unwrap();
        let (_, right) = row.as_chunks::<4>().0.split_at(usize::try_from(x).unwrap());
        right[..usize::try_from(width).unwrap()].as_flattened()
    };
    let stride = usize::try_from(width.wrapping_mul(u32::from(converting.to().bits())).div_ceil(8)).unwrap();
    let mut out = vec![0; stride.wrapping_mul(usize::try_from(height).unwrap())];
    if let Some(first) = converting.lead(errors, y) {
        let mut unseen = vec![0; stride];
        for above in first..y {
            converting.row(errors, Run { x: 0, y: above, width }, part(0, above), &mut unseen);
        }
    }
    for (row, out) in (y..).zip(out.chunks_exact_mut(stride)) {
        converting.row(errors, Run { x, y: row, width }, part(x, row), out);
    }
    out
}

/// guest/wicspread.golden の、題が `wanted` に合う写しを全て同じ順に写して比べ、写しの数を返す。
fn replayed(wanted: impl Fn(&str) -> bool) -> usize {
    let golden = include_str!("../../../../guest/wicspread.golden");
    let mut lines = golden.lines().map(str::trim_end);
    let (mut picture, mut title, mut rect) = (Vec::new(), "", 0);
    let mut held: Option<(Converting, Errors)> = None;
    let (mut ordered, mut count) = (0_u32, 0_usize);
    while let Some(line) = lines.next() {
        if let Some(noise) = line.strip_prefix("noise=") {
            let mut whole = noise.to_owned();
            // 長い値は続きの行に分かれている。
            while let Some(more) = lines.clone().next().and_then(|line| line.trim_start().strip_prefix('=')) {
                whole.push_str(more);
                lines.next();
            }
            picture = hex(&whole);
        } else if let Some(bytes) = line.trim_start().strip_prefix("is=") {
            let mut whole = bytes.to_owned();
            while let Some(more) = lines.clone().next().and_then(|line| line.trim_start().strip_prefix('=')) {
                whole.push_str(more);
                lines.next();
            }
            if let Some((converting, errors)) = &mut held {
                let shown = copied(converting, errors, &picture, [rect >> 12, rect >> 8 & 15, (rect >> 4 & 15).wrapping_add(1), (rect & 15).wrapping_add(1)]);
                assert_eq!(shown, hex(&whole), "{title} {rect:x}");
                count = count.wrapping_add(1);
            }
        } else if let Some((at, _)) = line.trim_start().strip_prefix("0x").and_then(|line| line.split_once(" copy=0x00000000")) {
            rect = u32::from_str_radix(at, 16).unwrap();
        } else {
            title = line.split([' ', '=']).find(|word| !word.is_empty()).unwrap();
            ordered = ordered.wrapping_add(u32::from(title == "ordered"));
            let grays = |kind| Some(Palette::predefined(kind, false));
            let (to, palette, dither) = match title {
                "idx8" | "narrow" => (Format::Index(Depth::Eight), grays(Predefined::Halftone216), 8),
                "idx4" => (Format::Index(Depth::Four), grays(Predefined::Gray16), 8),
                "bw" => (Format::BlackWhite, None, 8),
                "gray4" => (Format::Gray4, None, 8),
                "bgr555" => (Format::Bgr555, None, 1),
                "bgr565" => (Format::Bgr565, None, 1),
                "ordered" => (Format::Index(Depth::Eight), grays(Predefined::Halftone256), ordered),
                "wake" => continue,
                other => panic!("知らない題: {other}"),
            };
            held = wanted(title).then(|| (converting(Format::Bgra32, to, palette.as_ref(), dither).unwrap(), Errors::default()));
        }
    }
    count
}

/// 誤差を散らした画素と、狭い行を挟んだ後に残る誤差は、Windows の答えと同じ。
#[test]
fn errors_spread_as_measured() {
    assert_eq!(replayed(|title| matches!(title, "narrow")), 270);
}

/// 続きでない行から写すと、0 行目から矩形の幅だけたどり直す。
#[test]
fn skipped_rows_are_walked_again() {
    assert!(replayed(|title| matches!(title, "idx8" | "idx4" | "bw" | "gray4")) > 100);
    let palette = Palette::predefined(Predefined::Halftone216, false);
    let spread = converting(Format::Bgra32, Format::Index(Depth::Eight), Some(&palette), 8).unwrap();
    let mut errors = Errors::default();
    assert!(spread.carries());
    assert_eq!((spread.lead(&errors, 0), spread.lead(&errors, 3)), (None, Some(0)));
    spread.row(&mut errors, Run { x: 0, y: 2, width: 1 }, &[1, 2, 3, 4], &mut [0]);
    assert_eq!((spread.lead(&errors, 3), spread.lead(&errors, 2)), (None, Some(0)));
    let plain = converting(Format::Bgra32, Format::Gray8, None, 8).unwrap();
    assert_eq!((plain.carries(), plain.lead(&errors, 9)), (false, None));
}

/// 並べるディザの模様は、矩形でなく絵の中の位置で決まる。幅が奇数の 16 ビットの矩形の終わりだけは、矩形の三列目の模様になる。
#[test]
fn patterns_follow_the_place() {
    assert_eq!(replayed(|title| title == "ordered"), 14);
    assert!(replayed(|title| title.starts_with("bgr5")) > 100);
}

/// 模様の一枚には、1 から順位の数までの順位がある。二重の渦の 8x8 には 26 が無く、29 が代わりにある。
#[test]
fn patterns_hold_every_rank() {
    use Pattern::{Bayer4, Bayer8, Bayer16, Dual4, Dual8, Spiral4, Spiral8};
    for (pattern, side) in [(Bayer4, 4), (Bayer8, 8), (Bayer16, 16), (Spiral4, 4), (Spiral8, 8), (Dual4, 4), (Dual8, 8)] {
        let mut ranks: Vec<u32> = (0..side * side).map(|at| pattern.rank(at % side, at / side)).collect();
        ranks.sort_unstable();
        let copies = side * side / pattern.ranks();
        let mut wanted: Vec<u32> = (0..side * side).map(|at| at / copies + 1).collect();
        if pattern == Dual8 {
            for rank in wanted.iter_mut().filter(|rank| **rank == 26) {
                *rank = 29;
            }
            wanted.sort_unstable();
        }
        assert_eq!(ranks, wanted, "{pattern:?}");
    }
}

/// 透明な画素は、索引では透明な黒に最も近い色の最初の番目、白黒では 0 になる。
#[test]
fn clear_pixels_take_the_entry_nearest_to_nothing() {
    let palette = Palette::custom(vec![0xffff_ffff, 0x0a00_0000, 0x0000_000a, 0xff00_0000]).unwrap();
    let order = |to, target, dither| Order { from: Format::Bgra32, source: None, to, target, dither, clear: 128 };
    let pixels = [255, 255, 255, 127, 255, 255, 255, 128, 0, 0, 0, 0];
    assert_eq!(clear_below(50.0), Some(128));
    for dither in [Dither::None, Dither::Spread] {
        let mut out = [0; 3];
        Converting::new(order(Format::Index(Depth::Eight), Some(&palette), dither)).unwrap().row(&mut Errors::default(), Run { x: 0, y: 0, width: 3 }, &pixels, &mut out);
        assert_eq!(out, [1, 0, 1], "{dither:?}");
        let mut out = [0];
        Converting::new(order(Format::BlackWhite, None, dither)).unwrap().row(&mut Errors::default(), Run { x: 0, y: 0, width: 3 }, &pixels, &mut out);
        assert_eq!(out, [0b0100_0000], "{dither:?}");
    }
}

/// 模様を受けるのは、ハーフトーンのパレットの 8 ビットの索引と、16 ビットの三色 (4x4 だけが変える) だけ。
#[test]
fn dithers_work_only_on_coarse_formats() {
    let (cube, grays) = (Palette::predefined(Predefined::Halftone8, true), Palette::predefined(Predefined::Gray16, false));
    let made = |to, target, dither| converting(Format::Bgra32, to, target, dither).map(|made| (made.from(), made.to()));
    for dither in 1..=7 {
        for (to, target) in [(Format::BlackWhite, None), (Format::Gray2, None), (Format::Gray4, None), (Format::Index(Depth::Eight), Some(&grays)), (Format::Index(Depth::Four), Some(&grays))] {
            assert_eq!(made(to, target, dither).unwrap_err(), Refused::Pattern, "{to:?} {dither}");
        }
        for to in [Format::Bgr555, Format::Gray8, Format::Cmyk32, Format::Bgra32] {
            assert_eq!(made(to, None, dither).unwrap(), (Format::Bgra32, to));
        }
        assert_eq!(made(Format::Index(Depth::Eight), Some(&cube), dither).unwrap(), (Format::Bgra32, Format::Index(Depth::Eight)));
    }
    assert_eq!(made(Format::Index(Depth::Eight), None, 8).unwrap_err(), Refused::TargetPalette);
    let pixel = [0x12, 0x34, 0x56, 0x78];
    let shown = |dither| {
        let mut out = [0; 2];
        converting(Format::Bgra32, Format::Bgr555, None, dither).unwrap().row(&mut Errors::default(), Run { x: 1, y: 0, width: 1 }, &pixel, &mut out);
        out
    };
    assert!(shown(1) != shown(0) && (2..=8).all(|dither| shown(dither) == shown(0)));
}

/// 値がそのまま番目になるパレットへは、どのディザでもバイトを写す。
#[test]
fn gray_palettes_keep_the_bytes() {
    let whole = Palette::predefined(Predefined::Gray256, false);
    let two = Palette::custom(vec![0xff00_0000, 0xffff_ffff]).unwrap();
    for dither in 0..=8 {
        let copy = converting(Format::Gray8, Format::Index(Depth::Eight), Some(&whole), dither).unwrap();
        assert!(copy.copies() && !copy.carries());
        let mut out = [0; 3];
        copy.row(&mut Errors::default(), Run { x: 0, y: 0, width: 3 }, &[7, 200, 99], &mut out);
        assert_eq!(out, [7, 200, 99]);
        assert!(converting(Format::BlackWhite, Format::Index(Depth::One), Some(&two), dither).unwrap().copies());
    }
    assert!(converting(Format::Bgra32, Format::Bgra32, None, 8).unwrap().copies());
    let back = Order { from: Format::Index(Depth::Eight), source: Some(&whole), to: Format::Gray8, target: None, dither: Dither::None, clear: 0 };
    assert!(!Converting::new(back).unwrap().copies());
}

proptest::proptest! {
    /// 前の行を引き継ぐ変換だけが、途中の行から写すときに先の行をたどる。そのまま写すと言う変換は、バイトを変えない。
    #[test]
    fn carrying_and_copying_conversions_behave_as_they_say(
        from in 0..Format::ALL.len(), to in 0..Format::ALL.len(), dither in 0_u32..10, kind in 0..2_usize, y in 1_u32..100,
        picture in proptest::collection::vec(proptest::num::u8::ANY, 64),
    ) {
        let (from, to) = (Format::ALL[from], Format::ALL[to]);
        let palettes = [Palette::predefined(Predefined::BlackWhite, false), Palette::predefined(Predefined::Gray256, false)];
        let Some(dither) = Dither::of(dither) else { return Ok(()) };
        let order = Order { from, source: palettes.get(kind), to, target: palettes.get(kind), dither, clear: 0 };
        let Ok(converting) = Converting::new(order) else { return Ok(()) };
        proptest::prop_assert_eq!(converting.lead(&Errors::default(), y), converting.carries().then_some(0));
        if converting.copies() {
            let bytes = usize::try_from(to.row_bytes(8)).unwrap();
            let mut out = vec![0; bytes];
            converting.row(&mut Errors::default(), Run { x: 0, y, width: 8 }, &picture, &mut out);
            proptest::prop_assert_eq!(&out[..], &picture[..bytes]);
        }
    }
}
