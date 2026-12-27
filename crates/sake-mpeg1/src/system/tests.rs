use proptest::prelude::*;

use super::{Declared, Elementary, Payload, Splitter, Streams, Ticks};
use crate::Broken;

/// 番号 `id`、中身 `body` の組。
fn packet(id: u8, body: &[u8]) -> Vec<u8> {
    let [low, high, ..] = body.len().to_le_bytes();
    [&[0, 0, 1, id, high, low], body].concat()
}

/// 時刻の無いパックの頭。
const PACK: [u8; 12] = [0, 0, 1, 0xba, 0x21, 0, 1, 0, 1, 0x80, 0, 1];

/// 二つの映像と一つの音と、読み飛ばす部分のあるストリーム。
fn sample() -> Vec<u8> {
    [
        PACK.to_vec(),
        // システムヘッダと詰め物は中身を見ない。
        packet(0xbb, &[0, 0, 1, 0xe0, 0, 1, 0x0f]),
        packet(0xbe, &[0, 0, 1, 0xc0]),
        // 詰めた FF・入れ物の大きさ・見せる時刻 (上の 3 ビット 1、中 0x0002、下 0x0003)。
        packet(0xe0, &[0xff, 0xff, 0x40, 0x20, 0x23, 0x00, 0x05, 0x00, 0x07, b'a', b'b']),
        // 見せる時刻と復号の時刻。
        packet(0xc3, &[0x31, 0x00, 0x01, 0x00, 0x09, 0x11, 0, 1, 0, 1, b'x']),
        // 二つ目の映像は選ばない。
        packet(0xe1, &[0x0f, b'z']),
        packet(0xe0, &[0x0f, b'c']),
        PACK.to_vec(),
        packet(0xc3, &[0x21, 0x00, 0x01, 0x00, 0x0b, b'y']),
        vec![0, 0, 1, 0xb9],
    ]
    .concat()
}

#[test]
fn packets_split_by_their_stream() {
    let video = |data: &[u8], start| Some(Elementary { sounded: None, data: data.to_vec(), start });
    let stream = sample();
    let ticks = |high: u64, middle: u64, low: u64| Some(Ticks(high << 30 | middle << 15 | low));
    let split = Streams::of(&stream);
    assert_eq!(split, Ok(Streams { video: video(b"abc", ticks(1, 2, 3)), audio: video(b"xy", ticks(0, 0, 4)) }));
    assert_eq!(split.ok().and_then(|split| split.audio?.start).map(Ticks::count), Some(4));
    // 途中で終わる最後の組は、ある分だけ。
    let cut = [PACK.to_vec(), vec![0, 0, 1, 0xe0, 0, 9, 0x0f, b'q']].concat();
    assert_eq!(Streams::of(&cut), Ok(Streams { video: video(b"q", None), audio: None }));
    assert_eq!(Streams::of(&[0, 0, 1, 0xb3]), Err(Broken::Header));
    let broken = [PACK.to_vec(), packet(0xe0, &[0x80, 1])].concat();
    assert_eq!(Streams::of(&broken), Err(Broken::Header));
    assert_eq!(Streams::of(&[PACK.to_vec(), packet(0xe0, &[0xff])].concat()), Err(Broken::Cut));
}

/// どの大きさに区切って渡しても、分けた中身は同じ。
#[test]
fn any_cut_of_the_stream_splits_the_same() {
    let stream = sample();
    for size in 1..=stream.len() {
        let mut splitter = Splitter::default();
        let (mut video, mut audio) = (Vec::new(), Vec::new());
        for piece in stream.chunks(size) {
            assert_eq!(splitter.feed(piece), Ok(()), "{size}");
            video.extend(splitter.take_video());
            audio.extend(splitter.take_audio());
        }
        assert_eq!(splitter.finish(), Ok(()), "{size}");
        let packet = |data: &[u8], start| Payload { start, data: data.to_vec() };
        let ticks = |high: u64, middle: u64, low: u64| Some(Ticks(high << 30 | middle << 15 | low));
        assert_eq!(video, [packet(b"ab", ticks(1, 2, 3)), packet(b"c", None)], "{size}");
        assert_eq!(audio, [packet(b"x", ticks(0, 0, 4)), packet(b"y", ticks(0, 0, 5))], "{size}");
    }
    let mut wrong = Splitter::default();
    assert_eq!(wrong.feed(&[0, 0, 1]), Ok(()));
    assert_eq!(wrong.feed(&[0xb3]), Err(Broken::Header));
    assert_eq!(Splitter::default().finish(), Err(Broken::Header));
}

/// システムヘッダと最初のパックから、あるはずのストリームと速さが分かる。
#[test]
fn the_heads_tell_the_speed_and_the_streams() {
    // guest/mpegdec/clip.mpg と colours.mpg の頭。
    let pack = [0, 0, 1, 0xba, 0x21, 0, 1, 0, 1, 0x80, 0x07, 0xab];
    let head = |ids: &[u8]| [&pack[..], &packet(0xbb, &[&[0x80, 0x07, 0xab, 0x04, 0x21, 0xff], ids].concat())].concat();
    for (ids, declared) in [
        (&[0xe0, 0xe0, 0x19, 0xc0, 0xc0, 0x20][..], Declared { video: true, audio: true }),
        (&[0xe0, 0xe0, 0x56], Declared { video: true, audio: false }),
        (&[0xc0, 0xc0, 0x20], Declared { video: false, audio: true }),
    ] {
        let mut splitter = Splitter::default();
        assert_eq!((splitter.speed(), splitter.declared()), (None, Declared::default()));
        assert_eq!(splitter.feed(&head(ids)), Ok(()));
        assert_eq!((splitter.speed(), splitter.declared()), (Some(981), declared));
    }
    // 速さは印に挟まれた 22 ビットで、印の値は混ざらない。
    for (bytes, speed) in [([0x80, 0, 1], 0), ([0xff, 0xff, 0xff], 0x3f_ffff), ([0xc0, 0, 1], 0x20_0000), ([0x01, 0x02, 0x06], 0x8103)] {
        let mut splitter = Splitter::default();
        assert_eq!(splitter.feed(&[&pack[..9], &bytes].concat()), Ok(()));
        assert_eq!(splitter.speed(), Some(speed), "{bytes:02x?}");
    }
    // 途中で終わるパックの頭は、続きを待つ。
    let mut splitter = Splitter::default();
    assert_eq!(splitter.feed(&pack[..11]), Ok(()));
    assert_eq!(splitter.speed(), None);
    assert_eq!(splitter.feed(&pack[11..]), Ok(()));
    assert_eq!(splitter.speed(), Some(981));
}

/// 途中からの中身は、最初に揃う組から、同じ番号のものだけを分ける。
#[test]
fn a_tail_splits_from_its_first_packet() {
    let stream = sample();
    let mut whole = Splitter::default();
    assert_eq!(whole.finish(), Err(Broken::Header));
    let mut whole = Splitter::default();
    assert_eq!(whole.feed(&stream), Ok(()));
    let mut tail = whole.resumed();
    // 一つ目の映像の組の中身の途中から。
    let cut = stream.windows(2).position(|two| two == b"ab").unwrap_or(0);
    assert_eq!(tail.feed(stream.get(cut..).unwrap_or_default()), Ok(()));
    assert_eq!(tail.take_video(), [Payload { start: None, data: b"c".to_vec() }]);
    assert_eq!(tail.take_audio().len(), 2);
    // 選んだ番号は引き継ぐので、続きで先に来る別の音は選ばない。
    let mut tail = whole.resumed();
    assert_eq!(tail.feed(&[packet(0xc4, &[0x0f, b'n']), packet(0xc3, &[0x0f, b'y'])].concat()), Ok(()));
    assert_eq!(tail.take_audio(), [Payload { start: None, data: b"y".to_vec() }]);
}

proptest! {
    /// 途中からの続きは、切った所より後に頭のある組のうち、全体で選んだ番号のものを、時刻も中身もそのまま分ける。
    #[test]
    fn a_tail_holds_the_chosen_packets_after_the_cut(
        packets in prop::collection::vec((prop::sample::select(vec![0xE0u8, 0xE1, 0xC0, 0xC3, 0xBE]), prop::option::of(1..100u8), prop::collection::vec(1..=255u8, 1..6)), 0..9), at in 0..300usize,
    ) {
        let mut stream = PACK.to_vec();
        let mut heads = Vec::new();
        for (id, time, data) in &packets {
            heads.push(stream.len());
            let start = time.map_or(vec![0x0F], |time| vec![0x21, 0, 1, 0, time << 1 | 1]);
            stream.extend(packet(*id, &[start, data.clone()].concat()));
        }
        let mut whole = Splitter::default();
        prop_assert_eq!(whole.feed(&stream), Ok(()));
        let mut tail = whole.resumed();
        let at = at.min(stream.len());
        prop_assert_eq!(tail.feed(&stream[at..]), Ok(()));
        let expected = |kind: u8, from: usize| -> Vec<Payload> {
            let chosen = packets.iter().map(|(id, _, _)| *id).find(|id| id & 0xE0 == kind);
            let kept = packets.iter().zip(&heads).filter(|((id, _, _), head)| Some(*id) == chosen && id & 0xE0 == kind && **head >= from);
            kept.map(|((_, time, data), _)| Payload { start: time.map(|time| Ticks(time.into())), data: data.clone() }).collect()
        };
        prop_assert_eq!((tail.take_video(), tail.take_audio()), (expected(0xE0, at), expected(0xC0, at)));
        prop_assert_eq!((whole.take_video(), whole.take_audio()), (expected(0xE0, 0), expected(0xC0, 0)));
    }
}
