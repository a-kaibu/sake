//! GIF の読み方の試験。

use crate::file::tests::matched;
use crate::{Close, Fault, File, Unread};

#[test]
fn animations_match_the_measured_rules() {
    assert_eq!(matched(&["gif-"]), 12);
}

#[test]
fn broken_animations_answer_as_windows() {
    assert_eq!(matched(&["broken-gif", "broken-big-gif", "cut-gif"]), 99);
}

/// 表に無い符号のある絵は作れるが、画素は読めない。
#[test]
fn codes_outside_the_table_are_refused() {
    // 2x1 の絵。符号は 3 ビットで、消去 (4) の次に、表にまだ無い 7。
    let data = b"GIF89a\x02\0\x01\0\xf0\x01\x02\x01\x02\x03\x04\x05\x06,\0\0\0\0\x02\0\x01\0\0\x02\x01\x3c\0;";
    let file = File::read(data).unwrap();
    assert_eq!(file.pictures.first().and_then(|picture| picture.pixels.as_ref().err()), Some(&Fault::Pixels));
}

/// 読み進められない区画は、初めの絵より前ならファイルの答えに、後ならそこまでの絵になる (guest/wickinds.golden)。
#[test]
fn files_stop_at_broken_sections() {
    let head = b"GIF89a\x01\0\x01\0\xf0\x01\x02\x01\x02\x03\x04\x05\x06".as_slice();
    let shot = b",\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0".as_slice();
    let read = |parts: &[&[u8]]| File::read(&[&[head], parts].concat().concat()).map(|file| file.pictures.len());
    // 途中で切れた区画は、ファイルの終わりに置く。
    let cut: [(&[u8], Fault); 3] = [(b"!\xfe\x05ab", Fault::Argument), (b"!\xf9\x04\x01", Fault::Argument), (b"!\xff\x0bNETS", Fault::Short)];
    for (part, fault) in cut {
        assert_eq!(read(&[part]), Err(Unread::Fault(fault)), "{part:?}");
        assert_eq!(read(&[shot, part]), Ok(1), "{part:?}");
    }
    let whole: [(&[u8], Fault); 4] = [
        (b";", Fault::Nothing),
        (b"\x07", Fault::Nothing),
        (b"!\xff\x0bNETSCAPE2.0\0", Fault::Argument),
        (b"!\xf9\x04\0\0\0\0\x02ab\0", Fault::Nothing),
    ];
    for (part, fault) in whole {
        assert_eq!(read(&[part, shot, b";"]), Err(Unread::Fault(fault)), "{part:?}");
        assert_eq!(read(&[shot, part, shot, b";"]), Ok(1), "{part:?}");
    }
    assert_eq!(read(&[b"\0\0\0", shot, b"\0", shot]), Ok(2));
}

/// guest/wiccuts.c の、絵の後に置く区画の並び。
const TAIL: &[u8] = b"\0!\xf9\x04\x01\0\0\x02\0!\xfe\x03abc\x02de\0!\xff\x0bNETSCAPE2.0\x03\x01\x05\0\0!\xff\x0bOTHERname12\x02\x01\x05\0\
!\xff\x04OTHE\0!\x01\x0c\0\0\0\0\x01\0\x01\0\x01\x01\0\x01\x01x\0!\x33\x02\x07\x07\0,\0\0\0\0\x01\0\x01\0\x80\x01\x02\x03\x04\x05\x06\x09\x02D\x01\0";

/// 区画を一バイトずつ短く切ると、絵が無ければファイルの、あれば無い絵の答えが、切れた所で変わる (guest/wiccuts.golden)。
#[test]
fn cut_sections_answer_as_windows() {
    let answer = |fault| match fault {
        Fault::Short => "0x88982f72",
        Fault::Range => "0x88982f05",
        Fault::Argument => "0x80070057",
        Fault::Unknown | Fault::Header | Fault::Empty | Fault::Pixels | Fault::Nothing | Fault::Overflow | Fault::Memory | Fault::Buffer | Fault::MetadataHeader | Fault::MetadataShape | Fault::Failed | Fault::Interface => panic!("{fault:?}"),
    };
    let head = b"GIF89a\x01\0\x01\0\xf0\x01\x02\x01\x02\x03\x04\x05\x06".as_slice();
    let shot = b",\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0".as_slice();
    let golden = include_str!("../../../../../guest/wiccuts.golden");
    let mut lines = golden.lines().map(str::trim_end);
    for cut in 0..=TAIL.len() {
        for shots in 0..3 {
            assert_eq!(lines.next().unwrap(), format!("open shots=0x{shots:08x} cut=0x{cut:08x}"));
            let file = File::read(&[head, &shot.repeat(shots), &TAIL[..cut]].concat());
            let decoder = lines.next().unwrap();
            if shots == 0 {
                let Err(Unread::Fault(fault)) = file else { panic!("{cut}: 絵が無い") };
                assert!(decoder.starts_with(&format!("  decoder={}", answer(fault))), "{cut}: {fault:?} {decoder}");
                continue;
            }
            let file = file.unwrap();
            let missing = lines.next().unwrap();
            let Close::Fault(fault) = file.scan.unwrap().end.close else { panic!("{cut}: 途中で終わる") };
            assert!(file.pictures.len() == shots && missing.starts_with(&format!("  frame={}", answer(fault))), "{cut}: {fault:?} {missing}");
            lines.by_ref().take(3).for_each(drop);
        }
    }
    assert_eq!(lines.next(), None);
}

#[test]
fn a_stage_lists_each_picture() {
    let head = b"GIF89a\x02\0\x01\0\xf0\x01\x00\x01\x02\x03\x04\x05\x06".as_slice();
    let repeat = b"!\xff\x0bNETSCAPE2.0\x03\x01\x05\x00\0".as_slice();
    let first = b",\0\0\0\0\x02\0\x01\0\0\x02\x02D\x01\0".as_slice();
    let control = b"!\xf9\x04\x09\x0a\x00\x01\0".as_slice();
    let second = b",\x01\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;".as_slice();
    let stage = super::stage(&[head, repeat, first, control, second].concat()).unwrap();
    assert_eq!((stage.screen, stage.background, stage.loops, stage.global.map(|colors| colors.len())), (crate::Size { width: 2, height: 1 }, 1, Some(5), Some(2)));
    let shown: Vec<_> = stage.shown.iter().map(|shot| (shot.left, shot.top, shot.delay, shot.disposal, shot.clear)).collect();
    assert_eq!(shown, [(0, 0, 0, 0, None), (1, 0, 10, 2, Some(1))]);
}

proptest::proptest! {
    /// どんな並びでも、絵の扱いは読んだ絵と同じ数になる。
    #[test]
    fn a_stage_agrees_with_the_pictures(tail in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..60)) {
        let data = [b"GIF89a\x02\0\x01\0\xf0\x01\x00\x01\x02\x03\x04\x05\x06,\0\0\0\0\x02\0\x01\0\0\x02\x02D\x01\0".as_slice(), &tail].concat();
        if let (Some(stage), Ok(file)) = (super::stage(&data), File::read(&data)) {
            proptest::prop_assert_eq!(stage.shown.len(), file.pictures.len());
        }
    }
}
