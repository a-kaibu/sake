use proptest::prelude::*;

use crate::incoming::xmp;
use super::super::fake::Fake;
use super::*;

/// JFIF (縮小した絵は 2x1) と COM を持つ、走査の見出しまでの JPEG。
fn file(comment: usize) -> Vec<u8> {
    let mut data = vec![0xff, 0xd8, 0xff, 0xe0, 0, 22, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 96, 0, 96, 2, 1];
    data.extend_from_slice(&[9; 6]);
    data.extend_from_slice(&[0xff, 0xfe]);
    data.extend_from_slice(&u16::try_from(comment.saturating_add(2)).unwrap().to_be_bytes());
    data.resize(data.len().saturating_add(comment), b'x');
    data.extend_from_slice(&[0xff, 0xda, 0, 2, 1, 2, 3]);
    data
}

/// 走査の見出しまで読んだ JPEG。
fn found(data: &[u8], base: u64) -> Jpeg {
    Jpeg { base, size: u64::try_from(data.len()).unwrap(), bytes: data.to_vec() }
}

/// `data` の流れを読み直す。`fail` 番目 (0 から) の呼び出しは失敗する。呼び順と結果を返す。
fn run(data: &[u8], fail: Option<usize>) -> (String, Marked) {
    drive(data, fail, false)
}

/// [`run`] の読み直し。`resume` なら、呼び出しのたびに状態を保存して読み戻しながら進める。
fn drive(data: &[u8], fail: Option<usize>, resume: bool) -> (String, Marked) {
    let mut stream = Fake::new(data);
    let Some((mut markers, mut ask)) = Markers::new(&found(data, 0)) else { return (String::new(), Marked::Unmeasured) };
    let mut calls = 0;
    loop {
        let mut answer = stream.answer(&ask);
        if fail == Some(calls) {
            answer.result = 0x8004_1234;
        }
        calls = calls.saturating_add(1);
        assert!(calls < 4000, "読み直しが終わらない: {}", stream.trace());
        if resume {
            markers = sake_save::read(&sake_save::write(&markers)).unwrap();
        }
        match markers.step(&answer) {
            Marked::Ask(next) => ask = next,
            done @ (Marked::Done | Marked::Failed(_) | Marked::Unmeasured) => return (stream.trace(), done),
        }
    }
}

/// 読み手の項目の呼び順。一つ目だけが移った位置を受け取り、どれも大きさ `end` の流れの終わりへ戻る。
fn pieces(end: usize, places: &[(u32, u32)]) -> String {
    let taken = places.iter().enumerate().map(|(index, (at, len))| {
        let unused = if index == 0 { "" } else { "n" };
        format!("s1:0 s0:{at}{unused} r{len} s0:{end}n")
    });
    taken.collect::<Vec<_>>().join(" ")
}

#[test]
fn a_jfif_and_a_comment_are_read_in_the_order_of_windows() {
    let data = file(5);
    let (trace, done) = run(&data, None);
    let end = data.len();
    let jfif = pieces(end, &[(4, 2), (2, 24), (6, 5), (11, 9), (20, 6)]);
    let comment = pieces(end, &[(28, 2), (26, 9), (28, 2), (30, 5)]);
    let left = format!("s0:{end}n");
    let expected = format!("s0:0 r{end} s1:0 s1:0 s1:0 {jfif} {left} s1:0 {comment} {left}");
    assert_eq!(trace, expected);
    assert_eq!(done, Marked::Done);
}

#[test]
fn a_long_header_is_read_as_it_is_passed() {
    let data = file(9000);
    let (trace, done) = run(&data, None);
    assert!(trace.starts_with("s0:0 r4096 s1:0 r4096 r4096 s1:0 s1:0 s1:0 s0:4 r2"), "{trace}");
    assert_eq!(done, Marked::Done);
}

#[test]
fn failures_follow_windows() {
    let data = file(5);
    let end = data.len();
    let mut stream = Fake::new(&data);
    let Some((mut markers, mut ask)) = Markers::new(&found(&data, 0)) else { panic!("測った並び") };
    assert!(!markers.made_readers());
    while let Marked::Ask(next) = markers.step(&stream.answer(&ask)) {
        ask = next;
    }
    assert!(markers.made_readers());
    assert_eq!(run(&data, Some(1)).1, Marked::Failed(BAD_IMAGE));
    // 塊を読み越えた後の位置の失敗は、その塊の読み手を作らないだけである。
    let (trace, done) = run(&data, Some(2));
    assert_eq!(done, Marked::Done);
    assert!(trace.contains("s0:28 r2"), "{trace}");
    assert!(!trace.contains("s0:4 r2"), "{trace}");
    for (fail, tail) in [
        (4, "s1:0".to_owned()),
        (5, format!("s1:0 s0:{end}n")),
        (6, format!("s0:4 s0:{end}n s0:{end}n")),
        (7, format!("r2 s0:{end}n s0:{end}n")),
        (8, format!("r2 s0:{end}n s0:{end}n")),
    ] {
        let (trace, done) = run(&data, Some(fail));
        assert_eq!(done, Marked::Failed(0x8004_1234), "{fail}");
        assert!(trace.ends_with(&tail), "{fail}: {trace}");
    }
}

/// 名乗りが `name` で中身が `body` の APP1 を持つ、走査の見出しまでの JPEG。
fn with_app1(name: &[u8], body: &[u8]) -> Vec<u8> {
    let mut data = vec![0xff, 0xd8, 0xff, 0xe1];
    data.extend_from_slice(&u16::try_from(name.len().saturating_add(body.len()).saturating_add(2)).unwrap().to_be_bytes());
    data.extend_from_slice(name);
    data.extend_from_slice(body);
    data.extend_from_slice(&[0xff, 0xda, 0, 2]);
    data
}

#[test]
fn an_exif_segment_is_read_by_its_plan() {
    // 項目の無い IFD。
    let data = with_app1(b"Exif\0\0", b"II*\0\x08\0\0\0\0\0\0\0\0\0");
    let end = data.len();
    let (trace, done) = run(&data, None);
    let items = pieces(end, &[(4, 2), (2, 24), (6, 6), (12, 8), (20, 2), (22, 4), (20, 2), (22, 4)]);
    assert!(trace.ends_with(&format!("s1:0 {items} s0:{end}n")), "{trace}");
    assert_eq!(done, Marked::Done);
    // TIFF の中身が無ければ、四つ目の項目は読まず、読み手を終える戻りの後で断る。
    let data = with_app1(b"Exif\0\0", b"");
    let end = data.len();
    let (trace, done) = run(&data, None);
    let items = pieces(end, &[(4, 2), (2, 10), (6, 6)]);
    assert!(trace.ends_with(&format!("s1:0 {items} s1:0 s0:{end}n s0:{end}n")), "{trace}");
    assert_eq!(done, Marked::Failed(0x8898_2f72));
}

#[test]
fn failures_in_photoshop_fields_are_passed_over() {
    // 解像度の項目 (中身 16 バイト) 一つの Photoshop の塊。
    let mut data = vec![0xff, 0xd8, 0xff, 0xed, 0, 44];
    data.extend_from_slice(b"Photoshop 3.0\x008BIM\x03\xed\0\0\0\0\0\x10");
    data.extend_from_slice(&[7; 16]);
    data.extend_from_slice(&[0xff, 0xda, 0, 2]);
    let (whole, done) = run(&data, None);
    assert_eq!(done, Marked::Done);
    let calls = whole.split(' ').count();
    // 失敗は、欄の読みより前の呼び出しと読み手を終える戻りだけが断りになる。
    let refused: Vec<bool> = (0..calls).map(|fail| matches!(run(&data, Some(fail)).1, Marked::Failed(_))).collect();
    let passed = refused.iter().filter(|&&refused| !refused).count();
    assert!(passed > 30, "{passed}: {refused:?}");
    assert_eq!(refused.last(), Some(&true));
}

#[test]
fn an_xmp_segment_is_read_twice() {
    let packet = b"<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\"/></rdf:RDF>";
    let data = with_app1(b"http://ns.adobe.com/xap/1.0/\0", packet);
    let end = data.len();
    let (trace, done) = run(&data, None);
    let items = pieces(end, &[(4, 2), (2, 33), (35, 76), (35, u32::try_from(packet.len()).unwrap())]);
    assert!(trace.ends_with(&format!("s1:0 {items} s1:0 s0:{end}n s0:{end}n")), "{trace}");
    assert_eq!(done, Marked::Done);
}

#[test]
fn a_long_xmp_packet_is_read_in_two_parts() {
    let mut packet = b"<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"/>".to_vec();
    packet.resize(5000, b' ');
    let data = with_app1(b"http://ns.adobe.com/xap/1.0/\0", &packet);
    let end = data.len();
    let (trace, done) = run(&data, None);
    let items = pieces(end, &[(4, 2), (2, 33), (35, 76), (35, 4092), (4127, 908)]);
    assert!(trace.ends_with(&format!("s1:0 {items} s1:0 s0:{end}n s0:{end}n")), "{trace}");
    assert_eq!(done, Marked::Done);
}

#[test]
fn a_broken_xmp_segment_is_refused_after_its_reads() {
    let data = with_app1(b"http://ns.adobe.com/xap/1.0/\0", b"<a></b>");
    let end = data.len();
    let (trace, done) = run(&data, None);
    let items = pieces(end, &[(4, 2), (2, 33), (35, 7), (35, 7), (35, 7)]);
    assert!(trace.contains(&format!("{items} s1:0 s0:{end}n")), "{trace}");
    assert_eq!(done, Marked::Failed(xmp::INVALID));
    // 根が違うと、開くときと同じ順に読んでから断る。
    let data = with_app1(b"http://ns.adobe.com/xap/1.0/\0", b"<abcde/>");
    let end = data.len();
    let (trace, done) = run(&data, None);
    let items = pieces(end, &[(4, 2), (2, 33), (35, 8), (35, 8)]);
    assert!(trace.contains(&format!("{items} s1:0 s0:{end}n")), "{trace}");
    assert_eq!(done, Marked::Failed(xmp::BAD_HEADER));
}

#[test]
fn other_segments_are_not_measured() {
    for data in [
        &b"\xff\xd8\xff\xe2\0\x0eICC_PROFILE\0\xff\xe2\0\x0eICC_PROFILE\0\xff\xda\0\x02"[..],
        b"\xff\xd8\xff\xed\0\x10Photoshop 9.9\0\xff\xda\0\x02",
        b"\xff\xd8\xff\xed\0\x10Photoshop 3.0\0\xff\xed\0\x10Photoshop 3.0\0\xff\xda\0\x02",
        &[0xff, 0xd8, 0xff, 0xe0, 0, 7, b'J', b'F', b'I', b'F', 0, 0xff, 0xda, 0, 2],
        &[0xff, 0xd8, 0xff, 0xe1, 0, 7, b'E', b'x', b'i', b'f', 0, 0xff, 0xda, 0, 2],
        &[0xff, 0xd8, 0xff, 0xfe, 0, 2, 0xff, 0xda, 0, 2],
        &[0xff, 0xd8, 0x00],
    ] {
        assert!(Markers::new(&found(data, 0)).is_none(), "{data:?}");
    }
    assert!(Markers::new(&found(&[0xff, 0xd8, 0xff, 0xda, 0, 2], 0)).is_some());
}

#[test]
fn unknown_segments_are_read_whole() {
    let mut data = vec![0xff, 0xd8, 0xff, 0xe5, 0, 40];
    data.resize(data.len().saturating_add(38), 7);
    data.extend_from_slice(&[0xff, 0xda, 0, 2]);
    let (trace, done) = run(&data, None);
    assert!(trace.contains("s0:4 r2 ") && trace.contains("s0:2n r33 ") && trace.contains("s0:2n r42 "), "{trace}");
    assert_eq!(done, Marked::Done);
}

#[test]
fn a_segment_that_straddles_a_read_is_passed_at_its_length() {
    let segment = |unknown| Segment { at: 4088, len: 100, jfif: None, unknown, probe: None, profile: false, later: Vec::new(), exif: None, photoshop: None, xmp: None, reading: None };
    assert_eq!((segment(true).passed(), segment(false).passed()), (4092, 4190));
}

#[test]
fn the_stream_is_read_again_from_its_start() {
    let data = file(5);
    let answer = |bytes: &[u8]| Answer { result: 0, value: 0, bytes: bytes.to_vec() };
    let read = |base, bytes: &[u8]| {
        let (mut markers, _) = Markers::new(&found(&data, base)).unwrap();
        markers.step(&answer(&[]));
        markers.step(&answer(bytes))
    };
    assert_eq!(read(7, &[0; 16]), Marked::Failed(BAD_IMAGE));
    assert_eq!(read(7, &data), Marked::Unmeasured);
    assert_eq!(read(0, &[0; 16]), Marked::Unmeasured);
}

#[test]
fn an_app14_segment_reads_the_header_again() {
    let mut data = vec![0xff, 0xd8, 0xff, 0xee, 0, 14];
    data.extend_from_slice(b"Adobe\0d\x80\0\0\0\x01");
    data.extend_from_slice(&[0xff, 0xda, 0, 2]);
    let end = data.len();
    let (trace, done) = run(&data, None);
    let start = format!("s0:0 r{end} s1:0 s0:0 r{end} s1:0 s1:0 s0:4 r2 s0:{end}n s1:0 s0:2n r16 ");
    assert!(trace.starts_with(&start), "{trace}");
    assert_eq!(done, Marked::Done);
    // 読み直しの移動と読みの失敗は測っていない。
    for fail in [3, 4] {
        assert_eq!(run(&data, Some(fail)).1, Marked::Unmeasured, "{fail}");
    }
}

/// 印 `marker` で中身が 12 バイトの塊だけを持つ JPEG。
fn only(marker: u8) -> Vec<u8> {
    let mut data = vec![0xff, 0xd8, 0xff, marker, 0, 14];
    data.extend_from_slice(b"Other\0\0\0\0\0\0\0");
    data.extend_from_slice(&[0xff, 0xda, 0, 2]);
    data
}

#[test]
fn app2_and_app13_are_read_as_they_are_passed() {
    for (marker, probe, calls) in [(0xe2, "s1:0 s1:0 s0:4 r2 s0:22n s0:2n r16 s0:22n", 8), (0xed, "s1:0 s0:6n r10 s0:22n", 4)] {
        let data = only(marker);
        let (trace, done) = run(&data, None);
        let start = format!("s0:0 r22 s1:0 {probe} s1:0 s1:0 s0:4 r2 s0:22n s1:0 s0:2n r16 ");
        assert!(trace.starts_with(&start), "{marker}: {trace}");
        assert_eq!(done, Marked::Done);
        // 先の読みの失敗は測っていない (移動と読み戻しの失敗も同じ)。
        for fail in (0..calls).map(|call| 3_usize.saturating_add(call)) {
            assert_eq!(run(&data, Some(fail)).1, Marked::Unmeasured, "{marker} {fail}");
        }
    }
    assert_eq!(Segment { at: 2, len: 14, jfif: None, unknown: true, probe: None, profile: false, later: Vec::new(), exif: None, photoshop: None, xmp: None, reading: None }.probed(0, 0), None);
    let (mut markers, _) = Markers::new(&found(&only(0xed), 0)).unwrap();
    // 10 バイトに満たない先の読みは測っていない。
    let cut = only(0xed);
    let mut stream = Fake::new(&cut[..12]);
    let mut ask = Ask::Go { at: 0 };
    let done = loop {
        match markers.step(&stream.answer(&ask)) {
            Marked::Ask(next) => ask = next,
            done @ (Marked::Done | Marked::Failed(_) | Marked::Unmeasured) => break done,
        }
    };
    assert_eq!(done, Marked::Unmeasured);
}

#[test]
fn a_single_icc_segment_is_read_like_any_app2() {
    let mut data = only(0xe2);
    let other = run(&data, None).0;
    data[6..18].copy_from_slice(b"ICC_PROFILE\0");
    assert_eq!(run(&data, None), (other, Marked::Done));
}

/// 番号と総数が `numbers` の、中身の無い ICC の塊を並べた JPEG。
fn profiles(numbers: &[[u8; 2]]) -> Vec<u8> {
    let mut data = vec![0xff, 0xd8];
    for pair in numbers {
        data.extend_from_slice(&[0xff, 0xe2, 0, 16]);
        data.extend_from_slice(b"ICC_PROFILE\0");
        data.extend_from_slice(pair);
    }
    data.extend_from_slice(&[0xff, 0xda, 0, 2]);
    data
}

#[test]
fn split_profiles_are_read_by_one_reader() {
    // 塊は 2 と 20 の位置で、長さは 18 バイト。長さの語を二つ、先頭から 33 バイト (18 と 15)、全体を二つの順。
    let data = profiles(&[[1, 2], [2, 2]]);
    let (trace, done) = run(&data, None);
    let reader = "s1:0 s1:0 s0:4 r2 s0:42n s1:0 s0:22 r2 s0:42n s1:0 s0:2n r18 s0:20n r15 s0:42n s1:0 s0:2n r18 s0:20n r18 s0:42n s0:42n";
    assert!(trace.ends_with(reader), "{trace}");
    assert_eq!(done, Marked::Done);
    // 二つ目の範囲の移動と読みの失敗は測っていない。
    let calls = trace.split(' ').count();
    let unmeasured = (0..calls).filter(|fail| run(&data, Some(*fail)).1 == Marked::Unmeasured).count();
    assert!(unmeasured > 0);
    // 全て 1/1 の塊は、それぞれの読み手が読む。
    let apart = run(&profiles(&[[1, 1], [1, 1]]), None).0;
    assert!(apart.contains("s0:4 r2 ") && apart.contains("s0:22 r2 s0:42n s1:0 s0:20n r18 s0:42n"), "{apart}");
    for numbers in [[[1, 2], [1, 2]], [[1, 1], [2, 1]]] {
        assert!(Markers::new(&found(&profiles(&numbers), 0)).is_none(), "{numbers:?}");
    }
}

/// 走査の見出しの前に置く塊。
fn segment() -> impl Strategy<Value = Vec<u8>> {
    let framed = |marker: u8, body: Vec<u8>| {
        let mut segment = vec![0xff, marker];
        segment.extend_from_slice(&u16::try_from(body.len().saturating_add(2)).unwrap().to_be_bytes());
        segment.extend(body);
        segment
    };
    let body = || proptest::collection::vec(any::<u8>(), 0..60);
    prop_oneof![
        (0u8..3, 0u8..3).prop_map(move |(wide, high)| {
            let mut jfif = b"JFIF\0\x01\x01\0\0\x60\0\x60".to_vec();
            jfif.extend_from_slice(&[wide, high]);
            jfif.resize(usize::from(wide).saturating_mul(usize::from(high)).saturating_mul(3).saturating_add(14), 9);
            framed(0xe0, jfif)
        }),
        (0xe3u8..0xf0, body()).prop_map(move |(marker, body)| framed(marker, body)),
        body().prop_map(move |body| framed(0xfe, body)),
        proptest::collection::vec(any::<u8>(), 0..20).prop_map(move |data| {
            let mut body = b"Photoshop 3.0\x008BIM\x03\xed\0\0".to_vec();
            body.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
            let odd = data.len() & 1;
            body.extend(data);
            body.resize(body.len().saturating_add(odd), 0);
            framed(0xed, body)
        }),
        (1u8..4, 1u8..4, body()).prop_map(move |(number, total, rest)| {
            let mut profile = PROFILE.to_vec();
            profile.extend_from_slice(&[number, total]);
            profile.extend(rest);
            framed(0xe2, profile)
        }),
    ]
}

proptest! {
    #[test]
    fn a_saved_reading_goes_on_as_before(segments in proptest::collection::vec(segment(), 0..6), fail in proptest::option::of(0usize..120)) {
        let mut data = vec![0xff, 0xd8];
        data.extend(segments.concat());
        data.extend_from_slice(&[0xff, 0xda, 0, 2]);
        // 塊の後の走査の中身。塊より後ろを読む前読みが、流れの終わりに当たらないようにする。
        data.extend_from_slice(&[0; 32]);
        let straight = run(&data, fail);
        prop_assert_eq!(&drive(&data, fail, true), &straight);
        if fail.is_none() && Markers::new(&found(&data, 0)).is_some() {
            prop_assert_eq!(straight.1, Marked::Done);
        }
        let mut stream = Fake::new(&data);
        if let Some((mut markers, mut ask)) = Markers::new(&found(&data, 0)) {
            while let Marked::Ask(next) = markers.step(&stream.answer(&ask)) {
                ask = next;
            }
            prop_assert_eq!(markers.made_readers(), !segments.is_empty());
        }
    }
}
