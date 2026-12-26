use proptest::collection::vec;
use proptest::prelude::*;

use super::{Facts, Moment, Progress, Stream, Unplayable, bit_rate};

const CLIP: &[u8] = include_bytes!("../../../../guest/mpegdec/clip.mpg");
const COLOURS: &[u8] = include_bytes!("../../../../guest/mpegdec/colours.mpg");

/// 一度に渡すバイト数。Windows の分け手の読む大きさ。
const PART: usize = 0x8000;

/// 頭と、終わりの塊を渡して分かったこと。流れの初めへ戻した動画と。
fn examined(data: &[u8]) -> Result<(Stream, Facts), Unplayable> {
    let mut stream = Stream::default();
    for part in data.chunks(PART) {
        stream.feed(part)?;
        if stream.facts()?.is_some() {
            break;
        }
    }
    if stream.facts()?.is_none() {
        stream.end()?;
    }
    let tail = stream.facts()?.map_or(0, |facts| facts.tail);
    let from = data.len().saturating_sub(usize::try_from(tail).map_err(|_| Unplayable::Shape)?);
    for part in data.get(from..).unwrap_or_default().chunks(PART) {
        stream.tail(part)?;
    }
    stream.rewind()?;
    let facts = stream.facts()?.ok_or(Unplayable::Unexamined)?;
    Ok((stream, facts))
}

/// 流したもの: 絵の時刻、PCM、絵を残したか。
#[derive(Debug, Default, PartialEq, Eq)]
struct Played {
    times: Vec<i64>,
    sound: Vec<u8>,
    cut: bool,
}

/// `part` バイトずつ渡して終わりまで流す。
fn played(stream: &mut Stream, data: &[u8], part: usize) -> Result<Played, Unplayable> {
    let mut out = Played::default();
    let mut parts = data.chunks(part);
    let (mut seen, mut heard) = (false, false);
    while !(seen && heard) {
        match parts.next() {
            Some(part) => stream.feed(part)?,
            None => stream.end()?,
        }
        while !seen {
            match stream.picture()? {
                Progress::Made(Moment(at)) => out.times.push(at),
                Progress::Wants => break,
                Progress::Over => seen = true,
                Progress::Cut => (seen, out.cut) = (true, true),
            }
        }
        while !heard {
            match stream.sound(1_000)? {
                Progress::Made(bytes) => out.sound.extend(bytes),
                Progress::Wants => break,
                Progress::Over | Progress::Cut => heard = true,
            }
        }
    }
    Ok(out)
}

/// 流れの中の組の、番号と中身の始まりと終わり。
struct Packet {
    id: u8,
    from: usize,
    to: usize,
}

/// 流れの、映像と音の組。
fn packets(data: &[u8]) -> Vec<Packet> {
    let mut found = Vec::new();
    let mut at = 0_usize;
    while let Some(head) = data.get(at..at.saturating_add(6)).and_then(|head| <[u8; 6]>::try_from(head).ok()) {
        let [_, _, _, id, high, low] = head;
        let to = at.saturating_add(if id == 0xba { 12 } else { usize::from(u16::from_be_bytes([high, low])).saturating_add(6) });
        if matches!(id, 0xc0 | 0xe0) {
            found.push(Packet { id, from: at.saturating_add(6), to });
        }
        at = to;
    }
    found
}

/// 種類 `id` の組の、書かれた時刻 (PTS だけ) を `by` だけ遅らせた流れ。
fn later(data: &[u8], id: u8, by: u32) -> Vec<u8> {
    let mut out = data.to_vec();
    for packet in packets(data).into_iter().filter(|packet| packet.id == id) {
        let body = out.get_mut(packet.from..packet.to).unwrap_or_default();
        let stuffing = body.iter().take_while(|byte| **byte == 0xff).count();
        let sized = if body.get(stuffing).is_some_and(|byte| byte >> 6 == 1) { 2 } else { 0 };
        let Some([a, b, c, d, e]) = body.get_mut(stuffing.saturating_add(sized)..).and_then(<[u8]>::first_chunk_mut::<5>) else { continue };
        if matches!(*a >> 4, 2 | 3) {
            let old = u32::from(*a >> 1 & 3) << 30 | u32::from(*b) << 22 | u32::from(*c >> 1) << 15 | u32::from(*d) << 7 | u32::from(*e >> 1);
            // 32 ビットまでの時刻を 2・8・7・8・7 に分け、2・7・7 の後に印の 1 を置く。
            let bits = |shift: u32, width: u32| {
                let [low, ..] = (old.wrapping_add(by) >> shift & !(u32::MAX << width)).to_le_bytes();
                low
            };
            (*a, *b, *c, *d, *e) = (*a & 0xf0 | bits(30, 2) << 1 | 1, bits(22, 8), bits(15, 7) << 1 | 1, bits(7, 8), bits(0, 7) << 1 | 1);
        }
    }
    out
}

#[test]
fn facts_are_ready_when_both_headers_are() -> Result<(), Unplayable> {
    let mut stream = Stream::default();
    assert_eq!(stream.facts(), Ok(None));
    for part in CLIP.chunks(100) {
        stream.feed(part)?;
        if let Some(facts) = stream.facts()? {
            let pictures = facts.pictures.ok_or(Unplayable::Absent)?;
            assert_eq!((pictures.width, pictures.height, pictures.bit_rate, pictures.time_code, pictures.period), (160, 120, 0x4_93e0, 0x1000, Moment(333_667)));
            assert_eq!(pictures.header.get(..4), Some(&[0, 0, 1, 0xb3][..]));
            assert_eq!(facts.sounds.map(|sounds| (sounds.rate, sounds.channels)), Some((44_100, 2)));
            assert_eq!((facts.tail, facts.length), (73_575, Moment(0)));
            return Ok(());
        }
    }
    Err(Unplayable::Unexamined)
}

#[test]
fn times_are_the_measured_ones() -> Result<(), Unplayable> {
    let (mut stream, facts) = examined(CLIP)?;
    let whole = played(&mut stream, CLIP, PART)?;
    assert_eq!(whole.times.get(..7), Some(&[0x1_aa6e, 0x6_c1d1, 0xb_d934, 0x10_f096, 0x16_07f9, 0x1b_1f5c, 0x20_36be][..]));
    // 音より映像が 3001 遅れても、時刻 0 は初めの音のまま。
    let late = later(CLIP, 0xe0, 3_001);
    let (mut stream, _) = examined(&late)?;
    assert_eq!(played(&mut stream, &late, PART)?.times.first(), Some(&442_611));
    assert_eq!(facts.pictures.map(|pictures| pictures.period), Some(Moment(333_667)));
    // 組に時刻の無い絵は、前の絵の一枚分の後。
    let (mut stream, facts) = examined(COLOURS)?;
    let period = facts.pictures.ok_or(Unplayable::Absent)?.period.0;
    let times = played(&mut stream, COLOURS, PART)?.times;
    assert!(times.len() > 20 && times.iter().zip(times.iter().skip(1)).all(|(one, next)| next - one == period), "{times:?}");
    Ok(())
}

#[test]
fn the_length_is_the_measured_one() -> Result<(), Unplayable> {
    for (name, data, length) in [("clip", CLIP.to_vec(), 0xe7_2fcf), ("sound+5002", later(CLIP, 0xc0, 5_002), 0xee_009a), ("colours", COLOURS.to_vec(), 0x93_80a2)] {
        let (stream, facts) = examined(&data)?;
        assert_eq!(facts.length, Moment(length), "{name}");
        assert_eq!(stream.facts()?, Some(facts), "{name}");
    }
    Ok(())
}

#[test]
fn a_stream_in_pieces_gives_every_picture_and_sample() -> Result<(), Unplayable> {
    let (mut stream, _) = examined(CLIP)?;
    let whole = played(&mut stream, CLIP, PART)?;
    // 45 枚の最後の二枚は残り、PCM は 58 フレーム。
    assert_eq!((whole.times.len(), whole.cut, whole.sound.len()), (43, true, 58 * 1_152 * 4));
    assert!(stream.frame().is_some());
    for part in [1_001, 0x1_0000] {
        stream.rewind()?;
        assert!(stream.frame().is_none());
        assert_eq!(played(&mut stream, CLIP, part)?, whole, "{part}");
    }
    Ok(())
}

/// 並びの終わりの符号が絵の中身に続けば全ての絵が出て、符号だけの組なら最後の二枚が残る。
#[test]
fn a_lone_end_code_does_not_end_the_pictures() -> Result<(), Unplayable> {
    let body = CLIP.strip_suffix(&[0, 0, 1, 0xb9]).unwrap_or(CLIP);
    for (size, code, count, cut) in [(5, &[0, 0, 1, 0xb7][..], 43, true), (6, &[0, 0, 0, 1, 0xb7][..], 45, false)] {
        let data = [body, &[0, 0, 1, 0xe0, 0, size, 0x0f], code].concat();
        let (mut stream, _) = examined(&data)?;
        let whole = played(&mut stream, &data, PART)?;
        assert_eq!((whole.times.len(), whole.cut), (count, cut), "{code:?}");
    }
    Ok(())
}

/// 映像より後に始まる音の前は、無音で埋まる。
#[test]
fn the_sound_waits_for_its_time() -> Result<(), Unplayable> {
    let (mut stream, _) = examined(CLIP)?;
    let whole = played(&mut stream, CLIP, PART)?.sound;
    let data = later(CLIP, 0xc0, 5_002);
    let (mut stream, _) = examined(&data)?;
    let sound = played(&mut stream, &data, PART)?.sound;
    // 映像の初めは元の音より 982.5 後。音は 4019 か 4020 (90 kHz) 遅れて始まる。
    let quiet = sound.len() - whole.len();
    assert!((1_969 * 4..=1_970 * 4).contains(&quiet), "{quiet}");
    assert!(sound.iter().take(quiet).all(|byte| *byte == 0));
    assert_eq!(sound.get(quiet..), Some(&whole[..]));
    Ok(())
}

#[test]
fn reading_goes_on_while_any_side_is_hungry() -> Result<(), Unplayable> {
    let (mut stream, _) = examined(CLIP)?;
    assert!(!stream.full());
    let mut copies = 0;
    while !stream.full() {
        stream.feed(CLIP.strip_suffix(&[0, 0, 1, 0xb9]).unwrap_or(CLIP))?;
        copies += 1;
        assert!(copies < 100);
    }
    // 映像の溜まりだけでも音の溜まりだけでも、続きを読む。
    assert!(copies > 1);
    let unread = |stream: &Stream| (stream.going.video.opened().map(super::Video::unread), stream.going.audio.opened().map(super::Audio::unread));
    let (video, audio) = unread(&stream);
    assert!(video > Some(super::PICTURES_AHEAD) && audio > Some(super::SOUNDS_AHEAD));
    while stream.sound(usize::MAX)? != Progress::Wants {}
    assert!(!stream.full());
    Ok(())
}

#[test]
fn what_windows_was_not_asked_is_refused() -> Result<(), Unplayable> {
    let fed = |data: &[u8]| -> Result<Option<Facts>, Unplayable> {
        let mut stream = Stream::default();
        stream.feed(data)?;
        stream.end()?;
        stream.facts()
    };
    // 流れでない中身。
    assert_eq!(fed(b"not a movie at all"), Err(Unplayable::Broken));
    // 並びの頭の、画素の形 (上の 4 ビット) と速さの符号 (下の 4 ビット)。
    let at = CLIP.windows(4).position(|code| code == [0, 0, 1, 0xb3]).ok_or(Unplayable::Absent)?;
    for (byte, refused) in [(0x14, None), (0x24, Some(Unplayable::Shape)), (0x18, Some(Unplayable::Shape))] {
        let mut data = CLIP.to_vec();
        if let Some(shape) = data.get_mut(at + 7) {
            *shape = byte;
        }
        assert_eq!(fed(&data).err(), refused, "{byte:#x}");
    }
    // システムヘッダにある音の組が、全て詰め物。
    let mut silent = CLIP.to_vec();
    for packet in packets(CLIP).into_iter().filter(|packet| packet.id == 0xc0) {
        if let Some(id) = silent.get_mut(packet.from - 3) {
            *id = 0xbe;
        }
    }
    assert_eq!(fed(&silent), Err(Unplayable::Absent));
    // 調べ終える前の復号と、調べ終えた後の調べ。
    assert_eq!(Stream::default().picture(), Err(Unplayable::Unexamined));
    assert_eq!(Stream::default().sound(1), Err(Unplayable::Unexamined));
    assert_eq!(examined(CLIP)?.0.tail(CLIP), Err(Unplayable::Unexamined));
    Ok(())
}

/// guest/dsmovie.ja-golden の、160x120 の形ごとの値と、割り切れる値・一枚の時間の無い値。
#[test]
fn bit_rates_are_the_measured_ones() {
    for (bytes, rate) in [(0x7080, 0x69_5d00), (0x9600, 0x8c_7c00), (0xe100, 0xd2_ba00), (0x1_2c00, 0x118_f800), (0x4b00, 0x46_3e00)] {
        assert_eq!(bit_rate(bytes, Moment(333_667)), Some(rate), "{bytes:#x}");
    }
    assert_eq!(bit_rate(1_000, Moment(400_000)), Some(200_000));
    assert_eq!(bit_rate(1, Moment(0)), None);
    assert_eq!(bit_rate(1, Moment(-1)), None);
    assert_eq!(bit_rate(u32::MAX, Moment(1)), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    /// 渡すバイトの区切り方を変えても、同じ絵の時刻と PCM になる。
    #[test]
    fn the_output_does_not_depend_on_how_the_bytes_are_cut(part in 1..20_000usize) {
        let (mut whole, _) = examined(CLIP).map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
        let (mut cut, _) = examined(CLIP).map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
        let expected = played(&mut whole, CLIP, PART).map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
        let found = played(&mut cut, CLIP, part).map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
        prop_assert_eq!(found, expected);
        // 最後に復号した絵も同じ。
        prop_assert!(cut.frame().is_some());
        prop_assert_eq!(cut.frame(), whole.frame());
    }

    /// 壊れたバイトを渡しても、止まらずに答える。
    #[test]
    fn broken_bytes_end_without_a_panic(changes in vec((any::<prop::sample::Index>(), any::<u8>()), 1..40), part in 1000..8000usize) {
        let mut data = CLIP.to_vec();
        for (at, byte) in changes {
            let index = at.index(data.len());
            data[index] = byte;
        }
        if let Ok((mut stream, _)) = examined(&data) {
            drop(played(&mut stream, &data, part));
        }
    }
}
