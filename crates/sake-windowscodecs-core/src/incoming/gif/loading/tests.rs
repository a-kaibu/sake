use proptest::prelude::*;

use super::super::super::fake::Fake;
use super::super::animation::{Animation, Step as Turned};
use super::super::tests::{PALETTE, application, comment, comment_of_length, control, driven, file, image};
use super::super::{Step, Walk};

/// 文字の拡張。
fn text() -> Vec<u8> {
    let mut out = vec![0x21, 0x01, 0x0c, 0, 0, 0, 0, 5, 0, 4, 0, 1, 1, 1, 0];
    out.extend_from_slice(b"\x02hi\0");
    out
}

/// 知らない種類の拡張。
fn unknown() -> Vec<u8> {
    b"\x21\x55\x03abc\x02de\0".to_vec()
}

/// 実機の記録の名前のファイル。
fn named(name: &str) -> Vec<u8> {
    let picture = || image(5, 4, 0, &[]);
    let small = |parts: &[Vec<u8>]| file((5, 4), &PALETTE, parts);
    let large = || image(100, 60, 0, &[]);
    let reversed: Vec<u8> = PALETTE.iter().rev().copied().collect();
    let cut = |parts: &[Vec<u8>], less: usize| {
        let mut data = small(parts);
        data.pop();
        data.truncate(data.len().saturating_sub(less));
        data
    };
    match name {
        "two" => small(&[application(), control(), picture(), control(), image(3, 2, 1, &[])]),
        "com" => small(&[comment(), picture(), comment()]),
        "plain" => small(&[text(), picture(), text()]),
        "unk" => small(&[unknown(), picture(), unknown()]),
        "after" => small(&[picture(), comment(), application(), text(), control(), image(3, 2, 0, &[]), comment()]),
        "long" => small(&[comment_of_length(600), picture(), comment_of_length(300)]),
        "edge" => small(&[comment_of_length(4000), comment(), comment(), comment(), application(), picture(), comment()]),
        "wide" => file((100, 60), &PALETTE, &[large(), comment(), large(), comment(), image(5, 4, 0, &[])]),
        "lcl" => small(&[picture(), image(5, 4, 0, &reversed)]),
        "noend" => cut(&[picture(), control(), picture()], 0),
        "unkafter" => small(&[picture(), unknown(), picture(), comment()]),
        "noimg" => small(&[comment()]),
        "gcetail" => small(&[picture(), control()]),
        "cutdata" => cut(&[picture(), picture()], 6),
        "cutcom" => cut(&[picture(), comment()], 4),
        other => panic!("{other}"),
    }
}

/// `data` の流れを OnLoad でたどる。`fail` は失敗させる呼び出し (読みか移動) の番。
fn walked<'a>(data: &'a [u8], fail: Option<(&str, usize)>) -> (Fake<'a>, Step) {
    let mut fake = Fake::new(data);
    let end = driven(&mut fake, Walk::loading(), fail);
    (fake, end)
}

/// 実機の記録と同じ順に同じ大きさで呼び、その後の数え方も合う。
#[test]
fn the_order_matches_windows() {
    let mut wrong = Vec::new();
    for line in include_str!("windows.txt").lines() {
        let [name, kind, number, expected, counted]: [&str; 5] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let data = named(name);
        let fail = (kind != "made").then(|| (kind, number.parse().unwrap()));
        let (mut fake, end) = walked(&data, fail);
        let mut trace = fake.trace();
        let loaded = match end {
            Step::Loaded(loaded) => Some(*loaded),
            Step::Failed(_) => {
                trace.push_str(" s0:0n");
                None
            }
            end @ (Step::Ask(_) | Step::Found(_) | Step::Ended | Step::Unmeasured) => {
                wrong.push(format!("{name} {kind}{number} {end:.60?}"));
                continue;
            }
        };
        if trace != expected {
            wrong.push(format!("{name} {kind}{number}\n  実機 {expected}\n  sake {trace}"));
            continue;
        }
        let Some((frames, order)) = counted.split_once(':') else { continue };
        let mut animation = Animation::loaded(loaded.unwrap());
        fake.log.clear();
        let mut step = animation.count();
        for _ in 0..1000 {
            let Turned::Ask(ask) = step else { break };
            step = animation.answered(&fake.answer(&ask));
        }
        let again = fake.trace();
        if step != Turned::Known || again != order || animation.frames().to_string() != frames {
            wrong.push(format!("{name} {kind}{number} 数え {step:.40?} {}\n  実機 {frames} {order}\n  sake {again}", animation.frames()));
        }
    }
    assert!(wrong.is_empty(), "{} 件\n{}", wrong.len(), wrong.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}

/// 最初の絵の前の絵の記述子の失敗は、その HRESULT で断る。
#[test]
fn unmeasured_shapes_stop() {
    let named_data = [b"\x21\xff\x0bXMP DataXMP\x03abc\0".to_vec(), image(5, 4, 0, &[])];
    let short = [b"\x21\xff\x0aNETSCAPE2.\x03\x01\0\0\0".to_vec(), image(5, 4, 0, &[])];
    for parts in [named_data, short] {
        let data = file((5, 4), &PALETTE, &parts);
        assert_eq!(walked(&data, None).1, Step::Unmeasured);
    }
}

proptest! {
    /// どんなファイルでも、どの呼び出しが失敗しても、有限の回数で終わる。
    #[test]
    fn any_stream_ends(tail in proptest::collection::vec(any::<u8>(), 0..200), fail in 1_usize..60, read in any::<bool>()) {
        let mut data = file((5, 4), &PALETTE, &[image(5, 4, 0, &[])]);
        data.pop();
        data.extend(tail);
        let (_, end) = walked(&data, Some((if read { "read" } else { "seek" }, fail)));
        prop_assert!(!matches!(end, Step::Ask(_)));
    }
}
