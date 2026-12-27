//! APP2 と APP13 の先の読みと、ICC の色の情報の塊の読み順の試験。

use super::*;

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
