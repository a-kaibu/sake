//! 流れと読む所・色・付く情報の試験。

use super::*;

/// 参照の zlib の答えの一行。
struct Stream {
    data: Vec<u8>,
    len: usize,
    digest: u32,
    end: End,
    half: usize,
}

fn streams() -> impl Iterator<Item = Stream> {
    include_str!("../measured/streams.txt").lines().filter(|line| !line.starts_with('#')).map(|line| {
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
pub(in crate::file) fn guest_file(name: &str) -> Vec<u8> {
    files(include_str!("../../../../../guest/wicfiles.h")).into_iter().find(|(found, _)| *found == name).unwrap().1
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
    let profiled = Extras::new(vec![Profiles::Listed(1)]);
    for name in ["bmp", "gif", "png", "jpeg"] {
        assert_eq!(of(&guest_file(name)), Extras::default(), "{name}");
    }
    let with = |name: &str, at: usize, more: &[u8]| {
        let mut data = guest_file(name);
        data.splice(at..at, more.iter().copied());
        of(&data)
    };
    assert_eq!(with("png", 33, b"\0\0\0\x01iCCP\0\0\0\0\0"), profiled);
    assert_eq!(with("jpeg", 2, b"\xff\xe2\0\x10ICC_PROFILE\0\x01\x01"), profiled);
    assert_eq!(with("jpeg", 2, b"\xff\xff\xe1\0\x08Exif\0\0"), Extras::new(vec![Profiles::Broken(Fault::Short)]));
    assert_eq!(with("jpeg", 2, b"\xff\xe1\0\x07http\0"), Extras::default());
}

proptest::proptest! {
    #[test]
    fn extras_answer_by_their_frame(counts in proptest::collection::vec(0_u32..3, 0..5), frame in 0_u32..7) {
        let extras = Extras::new(counts.iter().copied().map(Profiles::Listed).collect());
        let told = usize::try_from(frame).ok().and_then(|at| counts.get(at).copied()).unwrap_or(0);
        proptest::prop_assert_eq!(extras.profiles(frame), Profiles::Listed(told));
    }
}
