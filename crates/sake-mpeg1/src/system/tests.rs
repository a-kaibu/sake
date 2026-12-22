use super::{Elementary, Splitter, Streams, Ticks};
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
    let video = |data: &[u8], start| Some(Elementary { data: data.to_vec(), start });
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
        assert_eq!((video.as_slice(), audio.as_slice()), (b"abc".as_slice(), b"xy".as_slice()), "{size}");
    }
    let mut wrong = Splitter::default();
    assert_eq!(wrong.feed(&[0, 0, 1]), Ok(()));
    assert_eq!(wrong.feed(&[0xb3]), Err(Broken::Header));
    assert_eq!(Splitter::default().finish(), Err(Broken::Header));
}
