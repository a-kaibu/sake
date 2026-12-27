use proptest::prelude::*;

use super::super::fake::Fake;
use super::super::{Answer, Ask};
use super::bytes::palette;
use super::{Found, Step, Walk};

mod created;
pub(super) use created::created;

/// 失敗させた呼び出しの返す HRESULT。
const INJECTED: u32 = 0x8004_1234;

/// 色が四つの全体のパレット。
pub(super) const PALETTE: [u8; 12] = [0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255];

/// 符号ごとに消去の符号を挟んだ LZW の画素 (符号の大きさ 2)。
fn lzw(width: usize, height: usize) -> Vec<u8> {
    let mut packed = Vec::new();
    let (mut bits, mut have) = (0_u32, 0_u32);
    let mut code = |value: u32| {
        bits |= value.checked_shl(have).unwrap();
        have = have.saturating_add(3);
        while have >= 8 {
            packed.push(bits.to_le_bytes()[0]);
            bits >>= 8;
            have = have.saturating_sub(8);
        }
    };
    code(4);
    for at in 0..width.saturating_mul(height) {
        let colour = at.saturating_mul(3).saturating_add(at.checked_div(width).unwrap()).checked_rem(4).unwrap();
        code(u32::try_from(colour).unwrap());
        code(4);
    }
    code(5);
    if have > 0 {
        packed.push(bits.to_le_bytes()[0]);
    }
    let mut data = vec![2];
    data.extend(blocks(&packed));
    data
}

/// 255 バイトまでの小塊に分けて、終わりの 0 を付ける。
fn blocks(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in data.chunks(255) {
        out.push(u8::try_from(part.len()).unwrap());
        out.extend_from_slice(part);
    }
    out.push(0);
    out
}

/// 絵の塊。
pub(super) fn image(width: u16, height: u16, at: u16, local: &[u8]) -> Vec<u8> {
    let mut out = vec![0x2c];
    for value in [at, at, width, height] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.push(if local.is_empty() { 0 } else { 0x81 });
    out.extend_from_slice(local);
    out.extend(lzw(usize::from(width), usize::from(height)));
    out
}

/// 図形の制御の拡張。
pub(super) fn control() -> Vec<u8> {
    vec![0x21, 0xf9, 4, 1, 10, 0, 1, 0]
}

/// 中身が 5 バイトのコメント。
pub(super) fn comment() -> Vec<u8> {
    b"\x21\xfe\x05hello\0".to_vec()
}

/// 繰り返しを示すアプリの拡張。
pub(super) fn application() -> Vec<u8> {
    b"\x21\xff\x0bNETSCAPE2.0\x03\x01\0\0\0".to_vec()
}

/// 中身が `len` バイトのコメント。
pub(super) fn comment_of_length(len: usize) -> Vec<u8> {
    let text: Vec<u8> = (0..len).map(|at| b'A'.saturating_add(u8::try_from(at.checked_rem(26).unwrap()).unwrap())).collect();
    let mut out = vec![0x21, 0xfe];
    out.extend(blocks(&text));
    out
}

/// 画面の大きさ `size` のファイル。
pub(super) fn file(size: (u16, u16), palette: &[u8], parts: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"GIF89a".to_vec();
    out.extend_from_slice(&size.0.to_le_bytes());
    out.extend_from_slice(&size.1.to_le_bytes());
    out.extend_from_slice(&[if palette.is_empty() { 0x70 } else { 0xf1 }, 0, 0]);
    out.extend_from_slice(palette);
    for part in parts {
        out.extend_from_slice(part);
    }
    out.push(b';');
    out
}

/// 5×4 の画面のファイル。
fn small(parts: &[Vec<u8>]) -> Vec<u8> {
    file((5, 4), &PALETTE, parts)
}

/// コメントの塊がちょうど `total` バイトになる中身の長さ。
fn comment_of(total: usize) -> Option<usize> {
    (1..9000).find(|&len: &usize| len.saturating_add(len.div_ceil(255)).saturating_add(3) == total)
}

/// `tail` の初めの塊が位置 `start` から始まるように、前にコメントを置く。
fn placed(start: usize, tail: &[Vec<u8>]) -> Vec<u8> {
    let want = start.saturating_sub(25);
    let mut parts = if let Some(len) = comment_of(want) {
        vec![comment_of_length(len)]
    } else {
        let rest = want.saturating_sub(comment_of_length(100).len());
        vec![comment_of_length(100), comment_of_length(comment_of(rest).unwrap())]
    };
    parts.extend_from_slice(tail);
    small(&parts)
}

/// 実機の記録の名前のファイル。
fn named(name: &str) -> Vec<u8> {
    let picture = || image(5, 4, 0, &[]);
    let wide = || image(100, 30, 0, &[]);
    let text = [b"\x21\x01\x0c".as_slice(), &[0; 12], b"\x02hi\0"].concat();
    let unknown = b"\x21\x99\x03abc\0".to_vec();
    let edge = |letter: char| name.strip_prefix(letter).and_then(|back| back.parse::<usize>().ok()).map(|back| 4096_usize.saturating_sub(back));
    match name {
        "one" => small(&[picture()]),
        "gce" => small(&[control(), picture()]),
        "com" => small(&[comment(), picture(), comment()]),
        "two" | "two4" => small(&[application(), control(), picture(), control(), image(3, 2, 1, &[])]),
        "two30" => file((100, 30), &PALETTE, &[control(), wide(), control(), wide()]),
        "local" => file((5, 4), &[], &[image(5, 4, 0, &PALETTE)]),
        "nopal" => file((5, 4), &[], &[picture()]),
        "cuthdr" => small(&[picture()]).get(..12).unwrap().to_vec(),
        "many" => small(&[control(), comment(), application(), comment(), comment(), picture()]),
        "g1" => small(&[control(), comment_of_length(5000), control(), picture()]),
        "g2" => small(&[comment_of_length(2000), comment_of_length(2000), comment_of_length(2000), picture()]),
        "g3" => small(&[comment_of_length(4062), control(), picture()]),
        "g4" => small(&[comment_of_length(5000), comment_of_length(5000), picture()]),
        "long" => small(&[blocks_application(200), picture()]),
        other => {
            if let Some(len) = other.strip_prefix('c').or_else(|| other.strip_prefix('k')).and_then(|len| len.parse().ok()) {
                small(&[comment_of_length(len), picture()])
            } else if let Some(start) = edge('d').or_else(|| edge('p')) {
                placed(start, &[picture()])
            } else if let Some(start) = edge('e') {
                placed(start, &[control(), picture()])
            } else if let Some(start) = edge('a') {
                placed(start, &[application(), picture()])
            } else if let Some(start) = edge('t') {
                placed(start, &[text, picture()])
            } else {
                placed(edge('u').unwrap(), &[unknown, picture()])
            }
        }
    }
}

/// 中身が `len` バイトの一つの小塊だけのアプリの拡張。
fn blocks_application(len: usize) -> Vec<u8> {
    let mut out = b"\x21\xff\x0bNETSCAPE2.0".to_vec();
    out.push(u8::try_from(len).unwrap());
    out.extend(vec![0; len]);
    out.push(0);
    out
}

/// `walk` の呼び出しに `fake` で答え、終わりの結果を返す。`fail` は失敗させる呼び出し (読みか移動) の番。
pub(super) fn driven(fake: &mut Fake<'_>, (mut walk, mut ask): (Walk, Ask), fail: Option<(&str, usize)>) -> Step {
    let (mut reads, mut seeks) = (0_usize, 0_usize);
    for _ in 0..2000 {
        let kind = match ask {
            Ask::Read { .. } => {
                reads = reads.saturating_add(1);
                Some(("read", reads))
            }
            Ask::Go { .. } | Ask::Back { .. } | Ask::Here => {
                seeks = seeks.saturating_add(1);
                Some(("seek", seeks))
            }
            Ask::Stat | Ask::Query { .. } | Ask::AddRef | Ask::Release => None,
        };
        let answer = if kind.is_some() && kind == fail {
            fake.log.push(match ask {
                Ask::Read { len } => format!("r{len}!"),
                Ask::Go { at } => format!("s0:{at}!"),
                Ask::Back { at } => format!("s0:{at}n!"),
                Ask::Here | Ask::Stat | Ask::Query { .. } | Ask::AddRef | Ask::Release => "s1:0!".to_owned(),
            });
            Answer { result: INJECTED, value: 0, bytes: Vec::new() }
        } else {
            fake.answer(&ask)
        };
        match walk.step(&answer) {
            Step::Ask(next) => ask = next,
            end @ (Step::Found(_) | Step::Loaded(_) | Step::Ended | Step::Cut | Step::Failed(_) | Step::Unmeasured) => return end,
        }
    }
    panic!("終わらない");
}

/// `data` の流れをたどる。呼び順と結果を返す。
fn walked(data: &[u8], fail: Option<(&str, usize)>) -> (String, Step) {
    let mut fake = Fake::new(data);
    let end = driven(&mut fake, Walk::new(), fail);
    (fake.trace(), end)
}

/// 実機の記録と同じ順に同じ大きさで呼ぶ。
#[test]
fn the_order_matches_windows() {
    let mut wrong = Vec::new();
    for line in include_str!("windows.txt").lines() {
        let [name, kind, number, expected]: [&str; 4] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let data = named(name);
        let fail = (kind != "made").then(|| (kind, number.parse().unwrap()));
        let (mut trace, end) = walked(&data, fail);
        let fine = match end {
            Step::Found(_) => true,
            Step::Failed(_) => {
                trace.push_str(" s0:0n");
                true
            }
            Step::Ask(_) | Step::Loaded(_) | Step::Ended | Step::Cut | Step::Unmeasured => false,
        };
        if !fine || trace != expected {
            wrong.push(format!("{name} {kind}{number}\n  実機 {expected}\n  sake {trace} {end:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// 読み終えた絵の中身。
#[test]
fn the_first_picture_is_reported() {
    let (_, end) = walked(&named("gce"), None);
    let Step::Found(found) = end else { panic!("{end:?}") };
    assert_eq!(found.data(), 44);
    assert_eq!(found.code, 2);
    let Found { screen, control, descriptor, at, .. } = found;
    assert_eq!(screen.len(), 25);
    assert_eq!(control, Some([1, 10, 0, 1]));
    assert_eq!(descriptor, [0, 0, 0, 0, 5, 0, 4, 0, 0]);
    assert_eq!(at, 33);
}

/// 画面の見出しの短い読みは、戻してから WINCODEC_ERR_STREAMREAD。
#[test]
fn every_failure_ends_the_walk() {
    let (_, end) = walked(&named("cuthdr"), None);
    assert_eq!(end, Step::Failed(0x8898_2f72));
}

/// パレットの長さは旗の下 3 ビットで決まる。
#[test]
fn the_palette_size_follows_the_flags() {
    assert_eq!(palette(0x70), 0);
    assert_eq!(palette(0xf1), 12);
    assert_eq!(palette(0x87), 768);
}

/// 測っていない形は止まる。
#[test]
fn unmeasured_shapes_stop() {
    let twelve = [b"\x21\xff\x0c".as_slice(), &[0; 12], b"\0"].concat();
    for data in [small(&[]), small(&[vec![0x42]]), placed(4090, &[twelve, image(5, 4, 0, &[])])] {
        assert_eq!(walked(&data, None).1, Step::Unmeasured);
    }
}

proptest! {
    /// どんなファイルでも、どの呼び出しが失敗しても、有限の回数で終わる。
    #[test]
    fn any_stream_ends(tail in proptest::collection::vec(any::<u8>(), 0..200), fail in 1_usize..40, read in any::<bool>()) {
        let mut data = small(&[]);
        data.pop();
        data.extend(tail);
        let (_, end) = walked(&data, Some((if read { "read" } else { "seek" }, fail)));
        prop_assert!(!matches!(end, Step::Ask(_)));
    }

    /// パレットは 2 のべきの色の 3 バイトずつ。
    #[test]
    fn a_palette_holds_whole_colours(flags in any::<u8>()) {
        let len = palette(flags);
        prop_assert_eq!(len.checked_rem(3), Some(0));
        prop_assert_eq!(flags & 0x80 == 0, len == 0);
    }
}
