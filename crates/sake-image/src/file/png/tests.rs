//! PNG の読み方の試験。途中で終わるか壊れた流れのファイルは、中身を圧縮しない区画に入れて組み立てる。

use super::{nearest, single};
use crate::file::tests::{blocks, code, digest, files, matched, number, numbers, opened, part, text, value};
use crate::file::{File, Needed, Partial, Picture, Stream, Tally, png_stream};

/// Adler-32 の検査の数 (RFC 1950)。組み立てる流れの終わりに置く。
fn adler(data: &[u8]) -> u32 {
    let (low, high) = data.iter().fold((1_u32, 0_u32), |(low, high), &byte| {
        let low = low.wrapping_add(u32::from(byte)) % 65521;
        (low, high.wrapping_add(low) % 65521)
    });
    high.wrapping_shl(16) | low
}

/// 流れの終わり方。番号は記録の番号。
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    /// 決まりどおり。
    Sound,
    /// 検査の数が違う。
    Sum,
    /// 決まりに無い区画が続く。
    Block,
    /// 終わりの印の無いまま終わる。
    Open,
}

impl End {
    fn of(word: &str) -> End {
        [End::Sound, End::Sum, End::Block, End::Open][hex(word)]
    }
}

fn hex(word: &str) -> usize {
    usize::from_str_radix(word, 16).unwrap()
}

/// 塊を足す。検査の数は 0 のまま (Windows は確かめない)。
fn chunk(file: &mut Vec<u8>, name: [u8; 4], body: &[u8]) {
    file.extend(u32::try_from(body.len()).unwrap().to_be_bytes());
    file.extend(name);
    file.extend(body);
    file.extend([0; 4]);
}

/// 8 ビットの灰色の絵のファイル。流れは `parts` の画素の塊に分けて入れる。
fn file(width: usize, height: usize, woven: bool, parts: &[&[u8]]) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = Vec::new();
    head.extend(u32::try_from(width).unwrap().to_be_bytes());
    head.extend(u32::try_from(height).unwrap().to_be_bytes());
    head.extend([8, 0, 0, 0, u8::from(woven)]);
    chunk(&mut out, *b"IHDR", &head);
    for part in parts {
        chunk(&mut out, *b"IDAT", part);
    }
    chunk(&mut out, *b"IEND", &[]);
    out
}

/// 中身を圧縮しない区画に入れた流れ。中身が無くても区画を置くかは、記録したゲストに合わせて `empty` で選ぶ。
fn stream(data: &[u8], end: End, empty: bool) -> Vec<u8> {
    let mut out = vec![0x78, 0x9c];
    if empty || !data.is_empty() {
        let len = u16::try_from(data.len()).unwrap();
        out.push(u8::from(matches!(end, End::Sound | End::Sum)));
        out.extend(len.to_le_bytes());
        out.extend((!len).to_le_bytes());
        out.extend(data);
    }
    match end {
        End::Sound => out.extend(adler(data).to_be_bytes()),
        End::Sum => out.extend((adler(data) ^ 1).to_be_bytes()),
        End::Block => out.push(7),
        End::Open => {}
    }
    out
}

fn picture(file: &[u8]) -> Option<Picture> {
    Some(File::read(file).ok()?.pictures.swap_remove(0))
}

/// 記録の「位置:値」の並び。どの位置の値も、その位置か前で最後に変わった値。
struct Steps(Vec<(usize, usize)>);

impl Steps {
    fn of(words: &[&str]) -> Steps {
        Steps(words.iter().map(|word| word.split_once(':').map(|(at, value)| (hex(at), hex(value))).unwrap()).collect())
    }

    fn at(&self, at: usize) -> usize {
        self.0.iter().rfind(|&&(start, _)| start <= at).unwrap().1
    }
}

/// `name` の組の記録の、名前の後の語。
fn recorded(name: &str) -> impl Iterator<Item = Vec<&'static str>> {
    let lines = include_str!("../measured/cuts.txt").lines().map(|line| line.split(' ').collect::<Vec<_>>());
    lines.filter(move |words| words[0] == name).map(|words| words[1..].to_vec())
}

/// 行の頭が 0、画素が 0x5a の中身。
fn flat(width: usize, count: usize) -> Vec<u8> {
    std::iter::once(0).chain(std::iter::repeat_n(0x5a, width)).cycle().take(count).collect()
}

/// 上から続けて画素の揃った行の数。その下にも画素があれば最上位のビットを立てる。記録したゲストの数え方と同じ。
fn kept(width: usize, height: usize, parts: &[&[u8]]) -> usize {
    let Some(picture) = picture(&file(width, height, false, parts)) else { return 0x8898_2f07 };
    let rows = picture.pixels.unwrap();
    let mut lines = (0..u32::try_from(height).unwrap()).map(|y| rows.row(y));
    let whole = lines.by_ref().take_while(|line| line.iter().all(|&byte| byte == 0x5a)).count();
    let row = |y: usize| rows.row(u32::try_from(y).unwrap());
    let mixed = (whole..height).any(|y| row(y).contains(&0x5a));
    whole | if mixed { 0x8000_0000 } else { 0 }
}

#[test]
fn errors_past_a_row_lose_it_within_a_portion() {
    for words in recorded("broken") {
        let (width, end, steps) = (hex(words[0]), End::of(words[1]), Steps::of(&words[2..]));
        let height = 20000 / (width + 1) + 2;
        let total = height * (width + 1);
        let jump = if width < 20 { 257 } else { 509 };
        for count in (1..total).step_by(jump).chain(total - 5..total + 5) {
            assert_eq!(kept(width, height, &[&stream(&flat(width, count), end, false)]), steps.at(count), "broken {width} {count}");
        }
    }
    for words in recorded("height") {
        let (width, steps) = (hex(words[0]), Steps::of(&words[1..]));
        for height in 1..1200 / (width + 1) + 4 {
            assert_eq!(kept(width, height, &[&stream(&flat(width, height * (width + 1)), End::Sum, false)]), steps.at(height), "height {width} {height}");
        }
    }
    for words in recorded("each") {
        let (width, steps) = (hex(words[0]), Steps::of(&words[1..]));
        for count in 1..=1500 {
            assert_eq!(kept(width, 1600 / (width + 1) + 1, &[&stream(&flat(width, count), End::Block, false)]), steps.at(count), "each {width} {count}");
        }
    }
    let steps = Steps::of(&recorded("tall").next().unwrap());
    for height in 40..=600 {
        assert_eq!(height - kept(99, height, &[&stream(&flat(99, height * 100), End::Sum, false)]), steps.at(height), "tall {height}");
    }
}

/// 流れを二つの塊に分けると、読む区切りが塊の頭から始まり直す。
#[test]
fn portions_start_again_at_every_chunk() {
    for words in recorded("split") {
        let (width, steps) = (hex(words[0]), Steps::of(&words[1..]));
        let whole = stream(&flat(width, 10 * (width + 1)), End::Sum, false);
        for tail in 0..60 {
            let (head, rest) = whole.split_at(whole.len() - tail);
            let parts: &[&[u8]] = if tail == 0 { &[head] } else { &[head, rest] };
            assert_eq!(kept(width, 10, parts), steps.at(tail), "split {width} {tail}");
        }
    }
    for words in recorded("second") {
        let count = 20000 + 1300 * hex(words[0]);
        let (whole, steps) = (stream(&flat(99, count), End::Sum, false), Steps::of(&words[1..]));
        for at in (300..=12000).step_by(97) {
            assert_eq!(kept(99, count / 100, &[&whole[..at], &whole[at..]]), steps.at(at), "second {count} {at}");
        }
    }
}

/// 組み込んだ順の 7 段の、左上と間隔。
const PASSES: [[usize; 4]; 7] = [[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]];

/// 組み込んだ順の中身の、行の頭なら真の並び。
fn heads(width: usize, height: usize) -> Vec<bool> {
    let mut out = Vec::new();
    for [left, top, across, down] in PASSES {
        let columns = width.saturating_sub(left).div_ceil(across);
        if columns != 0 {
            for _ in 0..height.saturating_sub(top).div_ceil(down) {
                out.push(true);
                out.extend(std::iter::repeat_n(false, columns));
            }
        }
    }
    out
}

fn woven(width: usize, height: usize, stream: &[u8]) -> impl Iterator<Item = u8> {
    let rows = picture(&file(width, height, true, &[stream])).unwrap().pixels.unwrap();
    (0..u32::try_from(height).unwrap()).flat_map(move |y| rows.row(y).to_vec())
}

#[test]
fn woven_pictures_keep_whole_passes() {
    for words in recorded("woven") {
        // 測った大きさは 8x8 と 33x17。
        let width = hex(words[0]);
        let height = if width == 8 { 8 } else { 17 };
        let (end, steps) = (End::of(words[1]), Steps::of(&words[2..]));
        let mut data: Vec<u8> = heads(width, height).into_iter().map(|head| if head { 0 } else { 0x5a }).collect();
        let total = data.len();
        data.extend([0x5a; 3]);
        for count in 0..=total + 3 {
            let found = woven(width, height, &stream(&data[..count], end, false)).filter(|&byte| byte == 0x5a).count();
            assert_eq!(found, steps.at(count), "woven {width} {count}");
        }
    }
    for words in recorded("weave") {
        let (width, height, filter) = (hex(words[0]), hex(words[1]), u8::try_from(hex(words[2])).unwrap());
        let (end, steps) = (End::of(words[3]), Steps::of(&words[4..]));
        let heads = heads(width, height);
        let total = heads.len();
        let value = |at: usize| u8::try_from(1 + at * 7 % 250).unwrap();
        let data: Vec<u8> = heads.into_iter().chain([false; 9]).enumerate().map(|(at, head)| if head { filter } else { value(at) }).collect();
        let mut count = 0;
        while count < total + 4 {
            let found = digest(woven(width, height, &stream(&data[..count], end, true)));
            assert_eq!(usize::try_from(found).unwrap(), steps.at(count), "weave {width} {height} {filter} {count}");
            // 測った位置: 2048 ごとの区切りの前後と終わりは 1 ずつ、ほかは 23 ずつ。
            let near = count & 2047;
            count += if (3..2020).contains(&near) && count + 6 <= total && total > 500 { 23 } else { 1 };
        }
    }
}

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
    let header = include_str!("../../../../../guest/wicpng.h");
    let golden = include_str!("../../../../../guest/wicpng.golden");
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
    let header = include_str!("../../../../../guest/wicpng.h");
    let golden = include_str!("../../../../../guest/wicpng.golden");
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
    let header = include_str!("../../../../../guest/wicpng.h");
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
