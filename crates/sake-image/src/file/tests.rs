//! 絵のファイルの読み方の試験。Windows の記録は measured のファイルと guest の記録、流れの答えは参照の zlib から写した。

use std::fmt::Write;

use super::inflate::{End, inflate};
use super::{Container, Extras, Fault, File, Picture, Reads, Rows, Unread};
use crate::Palette;

/// 32 ビットの FNV-1a。
pub(super) fn digest(bytes: impl IntoIterator<Item = u8>) -> u32 {
    bytes.into_iter().fold(0x811c_9dc5, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

/// 続けて書いた 16 進。
pub(super) fn text(bytes: impl IntoIterator<Item = u8>) -> String {
    bytes.into_iter().fold(String::new(), |mut out, byte| {
        write!(out, "{byte:02x}").unwrap();
        out
    })
}

/// 続けて書いた 16 進のバイト列。
pub(crate) fn bytes(hex: &str) -> Vec<u8> {
    hex.as_bytes().chunks(2).map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()).collect()
}

/// Windows の答えの番号。
pub(super) fn code(fault: Fault) -> u32 {
    match fault {
        Fault::Unknown => 0x8898_2f50,
        Fault::Header => 0x8898_2f07,
        Fault::Empty => 0x8898_2f61,
        Fault::Short => 0x8898_2f72,
        Fault::Pixels => 0x8898_2f60,
        Fault::Argument => 0x8007_0057,
        Fault::Nothing => 0x8898_2f62,
        Fault::Overflow => 0x8007_0216,
        Fault::Memory => 0x8007_000e,
        Fault::Range => 0x8898_2f05,
    }
}

/// kikizake の記録の一つのファイル。
pub(super) struct Files {
    pub(super) name: &'static str,
    pub(super) data: Vec<u8>,
    answer: &'static str,
}

impl Files {
    /// 名前が `prefix` で始まるファイル。
    pub(super) fn of(prefix: &str) -> impl Iterator<Item = Files> {
        include_str!("measured/files.txt").lines().filter(move |line| line.starts_with(prefix)).map(|line| {
            let (name, rest) = line.split_once(' ').unwrap();
            let (data, answer) = rest.split_once(' ').unwrap();
            Files { name, data: bytes(data), answer }
        })
    }
}

/// パレットの色を、記録と同じ 0xAARRGGBB の順に並べたバイト列。
fn colors(palette: &Palette) -> impl Iterator<Item = u8> {
    palette.colors().iter().flat_map(|color| color.to_be_bytes())
}

/// `[左, 上, 幅, 高さ]` の画素を、行ごとに左へ詰めた FNV-1a。
pub(super) fn part(picture: &Picture, [x, y, width, height]: [u32; 4]) -> String {
    let rows = match &picture.pixels {
        Ok(rows) => rows,
        Err(fault) => return format!("{:08x}", code(*fault)),
    };
    let bits = usize::from(picture.format.bits());
    let mut out = Vec::new();
    for y in (y..).take(usize::try_from(height).unwrap()) {
        let mut row = Vec::new();
        for byte in rows.row(y) {
            row.extend([7, 6, 5, 4, 3, 2, 1, 0].map(|bit| byte >> bit & 1));
        }
        let line: Vec<u8> = row.into_iter().skip(usize::try_from(x).unwrap().checked_mul(bits).unwrap()).take(usize::try_from(width).unwrap().checked_mul(bits).unwrap()).collect();
        // 半端なバイトの残りのビットは 0。
        out.extend(line.chunks(8).map(|bits| (0..8).fold(0, |byte, at| byte << 1 | bits.get(at).copied().unwrap_or(0))));
    }
    format!("{:08x}", digest(out))
}

/// 読んだファイルを、記録と同じ書き方にする。`like` は記録で、測ったところだけを書く。
fn told(data: &[u8], like: &str) -> String {
    let file = match File::read(data) {
        Ok(file) => file,
        Err(Unread::Fault(fault)) => return format!("{:08x}", code(fault)),
        Err(Unread::Unmeasured) => return "unmeasured".into(),
    };
    let container = match file.container {
        Container::Bmp => "bmp",
        Container::Gif => "gif",
        Container::Jpeg => "jpeg",
        Container::Png => "png",
    };
    let mut out = format!("{container} {}", file.pictures.len());
    for words in like.split(" | ").skip(1).map(|picture| picture.split(' ').collect::<Vec<_>>()) {
        write!(out, " | {}", words[0]).unwrap();
        let Some(picture) = file.pictures.get(words[0].parse::<usize>().unwrap()) else {
            // 無い番目の絵 (WINCODEC_ERR_FRAMEMISSING)。
            out.push_str(" 88982f01");
            continue;
        };
        for word in &words[1..] {
            if let Some(rect) = word.strip_prefix("px=") {
                let (whole, at) = ([0, 0, picture.size.width, picture.size.height], rect.split_once('@'));
                let area = at.map_or(whole, |(_, at)| at.split(',').map(|v| v.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap());
                write!(out, " px={}", part(picture, area)).unwrap();
                if let Some((_, at)) = at {
                    write!(out, "@{at}").unwrap();
                }
            } else if word.starts_with("pal=") {
                match &picture.palette {
                    Some(palette) => write!(out, " pal={}:{:08x}", palette.colors().len(), digest(colors(palette))).unwrap(),
                    None => out.push_str(" pal=-"),
                }
            }
        }
        if words.len() > 5 {
            let info = format!("{} {} {:?} {:.3} {:.3}", picture.size.width, picture.size.height, picture.format, picture.resolution[0], picture.resolution[1]);
            let info = info.replace("(One)", "1").replace("(Two)", "2").replace("(Four)", "4").replace("(Eight)", "8");
            let mut told: Vec<&str> = out.split(" | ").collect();
            let (at, rest) = told.pop().unwrap().split_once(' ').unwrap();
            let last = format!("{at} {info} {rest}");
            told.push(&last);
            out = told.join(" | ");
        }
    }
    out
}

/// 名前が `prefixes` のどれかで始まるファイルを読み、記録と比べる。比べた数を返す。
pub(super) fn matched(prefixes: &[&str]) -> usize {
    let files: Vec<Files> = prefixes.iter().flat_map(|prefix| Files::of(prefix)).collect();
    for file in &files {
        assert_eq!(told(&file.data, file.answer), file.answer, "{}", file.name);
    }
    files.len()
}

/// ゲストのヘッダーの、`name` の数の並び。
pub(super) fn numbers(header: &str, name: &str) -> Vec<u8> {
    let (_, rest) = header.split_once(&format!("{name}[] = {{")).unwrap();
    let (list, _) = rest.split_once("};").unwrap();
    let list = list.trim().trim_end_matches(',');
    list.split(',').map(|word| word.trim().parse().unwrap()).collect()
}

/// ゲストのヘッダーの、続けて並べたファイル。
pub(super) fn files(header: &str) -> Vec<(&str, Vec<u8>)> {
    let mut data = numbers(header, "small").into_iter();
    let named = header.lines().filter_map(|line| line.trim().strip_prefix("{\"")?.strip_suffix("},")?.split_once("\", "));
    named.map(|(name, len)| (name, data.by_ref().take(len.parse().unwrap()).collect())).collect()
}

/// 記録の一つのファイルの分の行から、初めの `key` の値を取り出す。
pub(super) fn value<'a>(lines: &[&'a str], key: &str) -> Option<&'a str> {
    let found = lines.iter().find_map(|line| line.trim_start().strip_prefix(key)?.strip_prefix('='))?;
    Some(found.split_once(" error=").map_or(found, |(value, _)| value))
}

/// `0x` で始まる番号。
pub(super) fn number(word: &str) -> u32 {
    u32::from_str_radix(word.strip_prefix("0x").unwrap(), 16).unwrap()
}

/// 倍精度の数の、記録の書き方。
fn double(value: f64) -> String {
    let bits = value.to_bits();
    format!("0x{:08x}:0x{:08x}", bits >> 32, bits & 0xffff_ffff)
}

/// 大きさ・形式・解像度の、記録の書き方。
fn outline(picture: &Picture) -> String {
    let format = format!("{:?}", picture.format).to_ascii_lowercase();
    let format = [("index(one)", "idx1"), ("index(two)", "idx2"), ("index(four)", "idx4"), ("index(eight)", "idx8"), ("bgra32", "bgra"), ("cmyk32", "cmyk"), ("blackwhite", "bw")]
        .into_iter()
        .find_map(|(ours, theirs)| (format == ours).then(|| theirs.to_owned()))
        .unwrap_or(format);
    let [across, down] = picture.resolution.map(double);
    format!("0x{:08x},0x{:08x} {format} {across} {down}", picture.size.width, picture.size.height)
}

/// 記録の答えと比べながら読む。読めない答えが同じなら `None`。
pub(super) fn opened(name: &str, data: &[u8], lines: &[&str]) -> Option<Picture> {
    let picture = match File::read(data) {
        Ok(mut file) => file.pictures.swap_remove(0),
        Err(Unread::Fault(fault)) => {
            assert_eq!(value(lines, "decoder").map(number), Some(code(fault)), "{name}");
            return None;
        }
        Err(Unread::Unmeasured) => panic!("{name}"),
    };
    assert_eq!(value(lines, "is"), Some(outline(&picture).as_str()), "{name}");
    Some(picture)
}

/// 記録を、`names` の行で始まる分に分ける。
pub(super) fn blocks<'a>(golden: &'a str, names: &[&str]) -> Vec<Vec<&'a str>> {
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    for line in golden.lines() {
        if names.contains(&line) {
            blocks.push(Vec::new());
        }
        if let Some(last) = blocks.last_mut() {
            last.push(line);
        }
    }
    blocks
}

/// ゲストのヘッダーのファイルごとの、名前・中身・記録の行。
pub(super) fn sections<'a>(header: &'a str, golden: &'a str) -> Vec<(&'a str, Vec<u8>, Vec<&'a str>)> {
    let files = files(header);
    let sections = blocks(golden, &files.iter().map(|(name, _)| *name).collect::<Vec<_>>());
    assert_eq!(files.len(), sections.len());
    files.into_iter().zip(sections).map(|((name, data), lines)| (name, data, lines)).collect()
}

#[test]
fn rows_without_data_are_blank() {
    let mut rows = Rows::new(vec![1, 2]);
    assert_eq!(rows.row(7), [1, 2]);
    rows.put(7, vec![3, 4]);
    assert_eq!((rows.row(6), rows.row(7), rows.row(8)), ([1, 2].as_slice(), [3, 4].as_slice(), [1, 2].as_slice()));
    assert_eq!(rows.take(7), [3, 4]);
    assert_eq!(rows.row(7), [1, 2]);
    assert_eq!(rows.take(9), [1, 2]);
}

#[test]
fn files_are_known_by_their_first_bytes() {
    let faults: [(&[u8], Fault); 9] = [
        (b"", Fault::Unknown),
        (b"B", Fault::Unknown),
        (b"BM", Fault::Short),
        (b"GIF88a", Fault::Unknown),
        (b"GIF89a", Fault::Short),
        (b"\x89PNG\r\n\x1a", Fault::Unknown),
        (b"\x89PNG\r\n\x1a\n", Fault::Header),
        (b"\xff", Fault::Unknown),
        (b"\xff\xd8", Fault::Empty),
    ];
    for (data, fault) in faults {
        assert_eq!(File::read(data), Err(Unread::Fault(fault)), "{data:?}");
    }
    let others: [&[u8]; 6] = [b"II*\0", b"MM\0*", b"II\xbc\x01", b"\0\0\x01\0", b"DDS ", b"RIFF\0\0\0\0WEBPVP8 "];
    for data in others {
        assert_eq!(File::read(data), Err(Unread::Unmeasured), "{data:?}");
    }
    let small = Files::of("bmp-12-24-bu").next().unwrap();
    assert_eq!(File::read(&small.data).unwrap().container, Container::Bmp);
}

/// 参照の zlib の答えの一行。
struct Stream {
    data: Vec<u8>,
    len: usize,
    digest: u32,
    end: End,
    half: usize,
}

fn streams() -> impl Iterator<Item = Stream> {
    include_str!("measured/streams.txt").lines().filter(|line| !line.starts_with('#')).map(|line| {
        let words: Vec<&str> = line.split(' ').collect();
        let end = match words[3] {
            "whole" => End::Whole,
            "cut" => End::Cut,
            bad => End::Bad(bad.strip_prefix("bad:").unwrap().parse().unwrap()),
        };
        let number = |word: &str| word.parse().unwrap();
        Stream { data: bytes(words[0]), len: number(words[1]), digest: u32::from_str_radix(words[2], 16).unwrap(), end, half: number(words[4]) }
    })
}

#[test]
fn streams_match_the_reference() {
    let mut count = 0;
    for stream in streams().filter(|stream| stream.end == End::Whole) {
        let found = inflate(&stream.data, &[], usize::MAX);
        assert_eq!((found.data.len(), digest(found.data.clone()), found.end), (stream.len, stream.digest, End::Whole), "{:02x?}", stream.data);
        // 半分だけ頼むと、初めの半分を出して止まる。
        if let Some(half) = (stream.len / 2).checked_sub(1) {
            let part = inflate(&stream.data, &[], half);
            assert_eq!((part.data.as_slice(), part.end), (&found.data[..half], End::More), "{:02x?}", stream.data);
        }
        count += 1;
    }
    assert!(count > 20);
}

#[test]
fn broken_streams_tell_where_they_break() {
    let mut bad = 0;
    for stream in streams() {
        let half = stream.data.len() / 2;
        let found = inflate(&stream.data, &[half], usize::MAX);
        assert_eq!((found.data.len(), digest(found.data), found.end), (stream.len, stream.digest, stream.end), "{:02x?}", stream.data);
        // 切れ目を通り過ぎていれば、そこまでのデータで出せた数を答える。
        assert!(found.seams.iter().all(|&seam| seam == stream.half), "{:?} {} {:02x?}", found.seams, stream.half, stream.data);
        bad += usize::from(matches!(stream.end, End::Bad(_)));
    }
    assert!(bad > 50);
}

/// guest/wicfiles.h の名前のファイル。
pub(super) fn guest_file(name: &str) -> Vec<u8> {
    files(include_str!("../../../../guest/wicfiles.h")).into_iter().find(|(found, _)| *found == name).unwrap().1
}

/// 読む所は、ゲストの作った IStream に Windows が出した要求と同じ。
#[test]
fn files_tell_where_they_are_read() {
    let of = |data: &[u8]| {
        let file = File::read(data).unwrap();
        (file.rest, file.pictures[0].reads)
    };
    let (rest, reads) = of(&guest_file("bmp"));
    assert_eq!((rest, [0, 1, 3, 4].map(|y| reads.line(y))), (Some(0x36), [Some((0x66, 0x75)), Some((0x56, 0x65)), Some((0x36, 0x45)), None]));
    let (rest, reads) = of(&guest_file("bmp8"));
    assert_eq!((rest, reads.line(0)), (Some(0x46), Some((0x5e, 0x63))));
    assert_eq!(of(&guest_file("png")), (Some(0x124), Reads::Ahead { end: Some(0x179) }));
    assert_eq!(of(&guest_file("png-plain")), (Some(0x29), Reads::Ahead { end: Some(0x7e) }));
    for (name, len) in [("gif", 0xae), ("jpeg", 0x2a2), ("jpeg-gray", 0x15f)] {
        let mut data = guest_file(name);
        let (rest, reads) = of(&data);
        assert!(rest == Some(len) && matches!(reads, Reads::Blocks { .. }), "{name}");
        data.resize(9000, 0);
        // 見出しは初めの塊に収まる。
        assert_eq!(of(&data).0, Some(4096), "{name}");
    }
    // 画素の塊が一度に読める数を超えるか、途中で終わる。
    let mut long = guest_file("png-plain");
    long.truncate(60);
    assert_eq!(of(&long), (Some(0x29), Reads::Ahead { end: None }));
    let mut packed = guest_file("bmp8");
    packed[30] = 1;
    assert_eq!(of(&packed), (Some(0x46), Reads::Once));
    packed[10] += 1;
    assert_eq!(of(&packed).0, None);
}

/// GIF の全体のパレットは、全体の表 (無ければ黒と白) に初めの絵の透明な番目を入れたもの。
#[test]
fn files_tell_their_own_palette() {
    let gif = |global: bool, local: bool, clear: bool| {
        let mut data = b"GIF89a\x01\0\x01\0".to_vec();
        data.extend([if global { 0x80 } else { 0 }, 0, 0]);
        data.extend(if global { &[10, 11, 12, 13, 14, 15][..] } else { &[] });
        data.extend(if clear { &[0x21, 0xf9, 4, 1, 0, 0, 1, 0][..] } else { &[] });
        data.extend([0x2c, 0, 0, 0, 0, 1, 0, 1, 0, if local { 0x80 } else { 0 }]);
        data.extend(if local { &[100, 101, 102, 103, 104, 105][..] } else { &[] });
        data.extend([2, 2, 0x44, 1, 0, 0x3b]);
        let mut file = File::read(&data).unwrap();
        [file.palette.unwrap(), file.pictures.swap_remove(0).palette.unwrap()].map(|palette| palette.colors().to_vec())
    };
    let (plain, global, local) = ([0xff00_0000, 0xffff_ffff], [0xff0a_0b0c, 0xff0d_0e0f], [0xff64_6566, 0xff67_6869]);
    for way in 0..8 {
        let (has_global, has_local, clear) = (way & 1 != 0, way & 2 != 0, way & 4 != 0);
        let seen = |[first, second]: [u32; 2]| vec![first, if clear { second & 0x00ff_ffff } else { second }];
        let whole = if has_global { global } else { plain };
        assert_eq!(gif(has_global, has_local, clear), [seen(whole), seen(if has_local { local } else { whole })], "{way}");
    }
    assert_eq!(File::read(&guest_file("png")).unwrap().palette, None);
}

#[test]
fn files_tell_their_extras() {
    let of = |data: &[u8]| File::read(data).unwrap().extras;
    let extras = |profile, thumbnail| Extras { profile, thumbnail };
    for name in ["bmp", "gif", "png", "jpeg"] {
        assert_eq!(of(&guest_file(name)), Extras::default(), "{name}");
    }
    let with = |name: &str, at: usize, more: &[u8]| {
        let mut data = guest_file(name);
        data.splice(at..at, more.iter().copied());
        of(&data)
    };
    assert_eq!(with("png", 33, b"\0\0\0\x01iCCP\0\0\0\0\0"), extras(true, false));
    assert_eq!(with("jpeg", 2, b"\xff\xe2\0\x0eICC_PROFILE\0"), extras(true, false));
    assert_eq!(with("jpeg", 2, b"\xff\xff\xe1\0\x07Exif\0"), extras(true, true));
    assert_eq!(with("jpeg", 2, b"\xff\xe0\0\x07JFXX\0"), extras(false, true));
    assert_eq!(with("jpeg", 2, b"\xff\xe1\0\x07http\0"), Extras::default());
}
