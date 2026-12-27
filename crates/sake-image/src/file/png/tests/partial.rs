//! 途中までの流れと精度の試験。

use super::*;

#[test]
fn meters_are_rounded_to_single_precision() {
    let mut count = 0;
    for words in recorded("meters") {
        let meters = u32::from_str_radix(words[0], 16).unwrap();
        for (meters, bits) in [(meters, words[1]), (meters.wrapping_mul(3), words[2])] {
            let mut out = file(1, 1, false, &[&stream(&[0, 0], End::Sound, true)]);
            let mut body = [meters.to_be_bytes(), meters.to_be_bytes()].concat();
            body.push(1);
            let rest = out.split_off(33);
            chunk(&mut out, *b"pHYs", &body);
            out.extend(rest);
            assert_eq!(picture(&out).unwrap().resolution.map(f64::to_bits), [u64::from_str_radix(bits, 16).unwrap(); 2], "{meters}");
            assert_eq!(single(f64::from(meters) * 0.0254).to_bits(), u64::from_str_radix(bits, 16).unwrap());
            count += 1;
        }
    }
    assert_eq!(count, 34);
}

/// PNG の小さいファイルの、左上の 8x4 までの画素とパレットの初めの 8 色を記録と比べる。
#[test]
fn pictures_match_the_measured_files() {
    let header = include_str!("../../../../../../guest/wicpng.h");
    let golden = include_str!("../../../../../../guest/wicpng.golden");
    let files = files(header);
    let titles: Vec<String> = files.iter().map(|(name, _)| format!("file {name}")).collect();
    let blocks = blocks(golden, &titles.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!((files.len(), blocks.len()), (119, 119));
    for ((name, data), lines) in files.iter().zip(blocks) {
        let Some(picture) = opened(name, data, &lines) else { continue };
        let frame: Vec<&str> = lines.iter().copied().take_while(|line| *line != " decoder's").collect();
        let listed = picture.palette.as_ref().map(|palette| {
            let hex = text(palette.colors().iter().take(8).flat_map(|color| color.to_le_bytes()));
            (u32::try_from(palette.colors().len()).unwrap(), hex)
        });
        assert_eq!(value(&frame, "count").filter(|_| value(&frame, "colors").is_some()).map(|_| ()), listed.as_ref().map(|_| ()), "{name}");
        if let Some((count, hex)) = &listed {
            assert_eq!(frame.iter().filter_map(|line| line.strip_prefix("  count=")).next_back().map(number), Some(*count), "{name}");
            assert_eq!(value(&frame, "colors"), Some(hex.as_str()), "{name}");
        }
        let copied = value(&frame, "copy").map(number);
        match &picture.pixels {
            Err(fault) => assert_eq!(copied, Some(code(*fault)), "{name}"),
            Ok(rows) => {
                let bits = picture.size.width.min(8) * u32::from(picture.format.bits());
                let len = usize::try_from(bits.div_ceil(8)).unwrap();
                let mut hex = String::new();
                for y in 0..picture.size.height.min(4) {
                    let mut line = rows.row(y)[..len].to_vec();
                    if bits % 8 != 0 {
                        *line.last_mut().unwrap() &= !(0xff_u8 >> (bits % 8));
                    }
                    hex.push_str(&text(line));
                }
                assert_eq!((copied, value(&frame, "pixels")), (Some(0), Some(hex.as_str())), "{name}");
            }
        }
    }
    assert_eq!(matched(&["png-", "broken-png", "broken-adam", "broken-big-png"]), 69);
}

/// フィルタを 1 から 4 まで使う 200x120 の絵の、途中で終わるか一つのバイトが違う流れ。
#[test]
fn filters_are_undone() {
    let header = include_str!("../../../../../../guest/wicpng.h");
    let golden = include_str!("../../../../../../guest/wicpng.golden");
    let big = numbers(header, "big");
    let same = |data: &[u8], lines: &[&str]| {
        let answer = match File::read(data) {
            Ok(file) => part(&file.pictures[0], [0, 0, 200, 120]),
            Err(_) => return assert_eq!(value(lines, "decoder"), Some("0x88982f07")),
        };
        let digest = lines.iter().find_map(|line| line.split_once(" digest=0x")).unwrap().1;
        assert_eq!(answer, digest);
    };
    let blocks = blocks(golden, &["whole", "file", "changed"]);
    same(&big, &blocks[0]);
    // 塊の見出しは 33 バイト目からで、中身はその 8 バイト後。
    let cuts = golden.lines().filter_map(|line| line.strip_prefix("cut="));
    for (cut, lines) in cuts.zip(blocks.iter().filter(|lines| lines[0] == "file")) {
        same(&big[..41 + usize::try_from(number(cut)).unwrap()], lines);
    }
    let spots: Vec<&str> = golden.lines().filter_map(|line| line.strip_prefix("spot=")).collect();
    assert_eq!(spots.len(), 12);
    for (spot, lines) in spots.into_iter().zip(blocks.iter().filter(|lines| lines[0] == "changed")) {
        let mut data = big.clone();
        data[41 + usize::try_from(number(spot)).unwrap()] ^= 0x55;
        same(&data, lines);
    }
    assert_eq!([nearest(1, 2, 3), nearest(10, 10, 10), nearest(0, 200, 100)], [1, 10, 100]);
}

#[test]
fn a_head_tells_what_the_whole_file_tells() {
    let header = include_str!("../../../../../../guest/wicpng.h");
    for (name, data) in files(header) {
        let Ok(whole) = File::read(&data) else { continue };
        let Some(at) = data.windows(4).position(|name| name == b"IDAT") else { panic!("{name}: 画素の塊が無い") };
        // パレットの塊が画素より後のファイルは、画素の塊の見出しまででは分からない。
        if data.windows(4).position(|name| name == b"PLTE").is_some_and(|palette| palette > at) {
            continue;
        }
        // 画素の塊の見出しまでを渡す。
        let head = File::head_of_png(data.get(..at.saturating_add(4)).unwrap_or(&data)).unwrap_or_else(|unread| panic!("{name}: {unread:?}"));
        let [head, whole] = [head, whole].map(|mut file| file.pictures.swap_remove(0));
        assert_eq!((head.size, head.format, head.resolution, head.palette), (whole.size, whole.format, whole.resolution, whole.palette), "{name}");
    }
    let mut unfinished = file(2, 2, false, &[&[]]);
    unfinished.truncate(33);
    assert!(File::head_of_png(&unfinished).is_err());
}

/// 幅 3 高さ 4 の白黒 8 ビットの絵の流れ (行の頭は 0)。
fn gray_rows() -> Vec<u8> {
    let data: Vec<u8> = (0..4).flat_map(|y| [0, y, 10, 20]).collect();
    stream(&data, End::Sound, false)
}

/// 絵 `whole` の画素の流れをどこで切っても、解けるバイト数が足りる行は全体を読んだ行と同じで、足りない行は `short` のとおり。
fn agrees_where_it_reaches(whole: &[u8], pixels: &[u8], height: u32, short: Option<&[u8]>) {
    // 頭は、画素の塊の名前まで。
    let head = &whole[..whole.windows(4).position(|name| name == b"IDAT").unwrap().saturating_add(4)];
    let full = picture(whole).unwrap().pixels.unwrap();
    for cut in 0..=pixels.len() {
        let read = Partial { head, pixels: &pixels[..cut] };
        let rows = read.picture().unwrap().pixels.unwrap();
        let reached = Tally::default().reach(&pixels[..cut]).unwrap();
        for y in 0..height {
            if reached >= read.needed(y.saturating_add(1)).unwrap().bytes {
                assert_eq!(rows.row(y), full.row(y), "{cut} {y}");
            } else if let Some(short) = short {
                assert_eq!(rows.row(y), short, "{cut} {y}");
            }
        }
    }
}

#[test]
fn a_partial_stream_gives_the_rows_it_reaches() {
    let pixels = gray_rows();
    let whole = file(3, 4, false, &[&pixels]);
    agrees_where_it_reaches(&whole, &pixels, 4, Some(&[0; 3]));
    let read = Partial { head: &whole, pixels: &pixels };
    assert_eq!(read.needed(3).unwrap(), Needed { bytes: 12, woven: false });
    assert_eq!(read.needed(9).unwrap(), Needed { bytes: 16, woven: false });
}

#[test]
fn a_partial_woven_stream_gives_the_rows_it_reaches() {
    // 幅 8 高さ 8 の組み込んだ絵。行の頭は 0 で、画素は場所ごとに違う値。
    let data: Vec<u8> = heads(8, 8).into_iter().zip(1..).map(|(head, value)| if head { 0 } else { value }).collect();
    let pixels = stream(&data, End::Sound, false);
    let whole = file(8, 8, true, &[&pixels]);
    agrees_where_it_reaches(&whole, &pixels, 8, None);
    let need = Partial { head: &whole, pixels: &pixels }.needed(8).unwrap();
    assert_eq!(need, Needed { bytes: data.len(), woven: true });
}

#[test]
fn a_tally_counts_what_a_whole_stream_makes() {
    let pixels = gray_rows();
    let mut tally = Tally::default();
    for cut in 0..=pixels.len() {
        assert_eq!(tally.reach(&pixels[..cut]), Tally::default().reach(&pixels[..cut]), "{cut}");
    }
    assert_eq!(tally.clone().reach(&pixels), Some(16));
    assert_eq!(Tally::default().reach(&[0x12, 0x34, 0x56]), None);
}

#[test]
fn a_stream_is_told_apart() {
    let rows = [0, 1, 2, 0, 3, 4];
    let of = |data: &[u8], end: End| png_stream(&file(2, 2, false, &[&stream(data, end, true)])).unwrap();
    assert_eq!(of(&rows, End::Sound), Stream::Whole);
    assert_eq!(of(&rows[..3], End::Sound), Stream::Broken);
    assert_eq!(of(&rows, End::Sum), Stream::Broken);
    assert_eq!(of(&rows, End::Block), Stream::Broken);
    assert_eq!(of(&rows, End::Open), Stream::Broken);
    assert_eq!(of(&[0, 1, 2, 0, 3, 4, 5], End::Sound), Stream::Odd);
    assert_eq!(of(&[5, 1, 2, 0, 3, 4], End::Sound), Stream::Odd);
}

proptest::proptest! {
    /// 画素の塊の見出しまでの読みは、後ろに何が来ても大きさと形式が全体と同じで、どこで壊れても止まらない。
    #[test]
    fn png_heads_do_not_depend_on_the_pixels(width in 1_usize..6, height in 1_usize..6, pixels in proptest::collection::vec(proptest::num::u8::ANY, 0..64), spot in 0_usize..41, byte: u8) {
        let mut data = file(width, height, false, &[&pixels]);
        let head = File::head_of_png(&data[..41]).unwrap();
        let picture = &head.pictures[0];
        proptest::prop_assert_eq!((picture.size.width, picture.size.height), (u32::try_from(width).unwrap(), u32::try_from(height).unwrap()));
        if let Ok(whole) = File::read(&data) {
            proptest::prop_assert_eq!((&whole.pictures[0].size, whole.pictures[0].format), (&picture.size, picture.format));
        }
        data[spot] = byte;
        let _checked = File::head_of_png(&data[..41]).is_ok();
    }
}
