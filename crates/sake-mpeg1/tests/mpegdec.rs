//! sake-mpeg1 の復号を、Windows 実機の復号器が同じストリームから出した標本 (guest/mpegdec.golden) と比べる。

use std::rc::Rc;

use proptest::prelude::{ProptestConfig, any, prop};
use proptest::{prop_assert_eq, proptest};
use sake_mpeg1::{Audio, Broken, Frame, Payload, Picture, Splitter, Streams, Ticks, Video, last_shown, sound_end};

const GOLDEN: &str = include_str!("../../../guest/mpegdec.golden");
const CLIP: &[u8] = include_bytes!("../../../guest/mpegdec/clip.mpg");
const COEFFICIENTS: &[u8] = include_bytes!("../../../guest/mpegdec/coefficients.mpg");
const COLOURS: &[u8] = include_bytes!("../../../guest/mpegdec/colours.mpg");

/// 一つの標本の大きさとハッシュ。
type Sample = (usize, u32);

/// golden の `name` の節の標本。
fn measured(name: &str) -> Result<Vec<Sample>, String> {
    let section = GOLDEN.lines().skip_while(|line| *line != name).skip(1).take_while(|line| line.starts_with(' '));
    let number = |digits: Option<&str>| digits.and_then(|digits| u32::from_str_radix(digits.strip_prefix("0x")?, 16).ok()).ok_or_else(|| format!("{name}: 読めない行"));
    let mut samples = Vec::new();
    for line in section.filter_map(|line| line.strip_prefix("  ")) {
        let mut fields = line.split(' ');
        let size = usize::try_from(number(fields.next())?).map_err(|error| error.to_string())?;
        samples.push((size, number(fields.next())?));
    }
    if samples.is_empty() { Err(format!("{name}: golden に標本が無い")) } else { Ok(samples) }
}

/// FNV-1a 32。
fn sample(bytes: &[u8]) -> Sample {
    (bytes.len(), bytes.iter().fold(0x811c_9dc5, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193)))
}

/// ストリームの全ての絵。
fn pictures(stream: &[u8]) -> Result<Vec<Rc<Frame>>, Broken> {
    let mut video = Video::open(Streams::of(stream)?.video.ok_or(Broken::Header)?.data)?;
    let mut frames = Vec::new();
    while let Some(frame) = video.next_frame()? {
        frames.push(frame);
    }
    Ok(frames)
}

/// DirectShow の RGB の絵 (下の行から) の画素の、先頭の `bytes` バイトずつ。
fn upside_down(frame: &Frame, bytes: usize) -> Vec<u8> {
    // 前の中身 (長さも値も違う) は残らない。
    let mut pixels = vec![0xAA; 7];
    frame.bgrx(&mut pixels);
    pixels.as_chunks::<4>().0.chunks(usize::from(frame.size().width())).rev().flatten().flat_map(|pixel| pixel.iter().copied().take(bytes)).collect()
}

#[test]
fn a_stream_decodes_to_the_measured_pictures() -> Result<(), String> {
    for (name, stream) in [("clip", CLIP), ("coefficients", COEFFICIENTS), ("colours", COLOURS)] {
        let frames = pictures(stream).map_err(|broken| format!("{name}: {broken:?}"))?;
        let all = |bytes: fn(&Frame) -> Vec<u8>| -> Vec<Sample> { frames.iter().map(|frame| sample(&bytes(frame))).collect() };
        assert_eq!(all(Frame::yuy2), measured(&format!("{name} yuy2"))?, "{name} yuy2");
        if name != "coefficients" {
            assert_eq!(all(|frame| upside_down(frame, 4)), measured(&format!("{name} rgb32"))?, "{name} rgb32");
        }
        if name == "clip" {
            assert_eq!(all(|frame| upside_down(frame, 3)), measured("clip rgb24")?, "clip rgb24");
        }
    }
    Ok(())
}

#[test]
fn frames_decode_to_the_measured_samples() -> Result<(), String> {
    let decode = || {
        let mut audio = Audio::open(Streams::of(CLIP)?.audio.ok_or(Broken::Header)?.data)?;
        let mut bytes = Vec::new();
        while let Some(frame) = audio.next_frame()? {
            bytes.extend(frame.into_iter().flat_map(i16::to_le_bytes));
        }
        Ok(bytes)
    };
    let bytes: Vec<u8> = decode().map_err(|broken: Broken| format!("{broken:?}"))?;
    let mut rest = bytes.as_slice();
    for (at, (size, hash)) in measured("clip pcm")?.into_iter().enumerate() {
        let (part, after) = rest.split_at_checked(size).ok_or("標本が足りない")?;
        assert_eq!(sample(part), (size, hash), "{at} 番目");
        rest = after;
    }
    assert!(rest.is_empty(), "標本が {} バイト余る", rest.len());
    Ok(())
}

/// 復号する前に溜めた要素ストリームから開く。ヘッダの終わりまでがまだ無ければ、溜めたまま `None`。
fn opened<T>(waiting: &mut Vec<Payload>, open: fn(&[Payload]) -> Result<T, Broken>) -> Result<Option<T>, Broken> {
    match open(waiting) {
        Err(Broken::Cut) => Ok(None),
        decoder => {
            waiting.clear();
            decoder.map(Some)
        }
    }
}

/// 組の中身をつないだもの。
fn joined(payloads: &[Payload]) -> Vec<u8> {
    payloads.iter().flat_map(|payload| payload.data.iter().copied()).collect()
}

/// `CLIP` を、`sizes` を繰り返した大きさずつ渡して復号した、全ての絵 (時刻つき) と標本。
fn in_pieces(sizes: &[usize]) -> Result<(Vec<Picture>, Vec<i16>), Broken> {
    let mut splitter = Splitter::default();
    let (mut early_video, mut early_audio) = (Vec::new(), Vec::new());
    let (mut video, mut audio) = (None, None);
    let (mut frames, mut samples) = (Vec::new(), Vec::new());
    let mut rest = CLIP;
    for size in sizes.iter().cycle() {
        let (piece, after) = rest.split_at(rest.len().min(*size));
        rest = after;
        if piece.is_empty() {
            break;
        }
        splitter.feed(piece)?;
        early_video.extend(splitter.take_video());
        early_audio.extend(splitter.take_audio());
        if video.is_none() {
            video = opened(&mut early_video, Video::timed)?;
        }
        if audio.is_none() {
            audio = opened(&mut early_audio, |payloads| Audio::open(joined(payloads)))?;
        }
        if let Some(video) = &mut video {
            for payload in std::mem::take(&mut early_video) {
                let before = video.unread();
                video.feed(&payload);
                assert_eq!(video.unread(), before.saturating_add(payload.data.len()));
            }
            while let Some(picture) = video.next_picture()? {
                frames.push(picture);
            }
            // 終わりの決まらない絵が残る。
            assert!(video.unread() > 0);
        }
        if let Some(audio) = &mut audio {
            let (before, more) = (audio.unread(), joined(&std::mem::take(&mut early_audio)));
            audio.feed(&more);
            assert_eq!(audio.unread(), before.saturating_add(more.len()));
            while let Some(frame) = audio.next_frame()? {
                samples.extend(frame);
            }
            // 音のフレームは続けて並ぶので、読んでいないのは一つのフレームに足りない分だけ。
            assert!(audio.unread() < 1_728, "{}", audio.unread());
        }
    }
    Ok((frames, samples))
}

/// 続けて渡して復号した絵は、全体を渡して復号した絵と同じ。
#[test]
fn pieces_decode_to_the_same_pictures() {
    let whole = pictures(CLIP);
    for size in [977, 0x8000] {
        assert_eq!(in_pieces(&[size]).map(|(pictures, _)| pictures.into_iter().map(|picture| picture.frame).collect()), whole, "{size}");
    }
}

/// 続けて渡して復号した音は、全体を渡して復号した音と同じ。
#[test]
fn pieces_decode_to_the_same_samples() {
    let whole = || {
        let mut audio = Audio::open(Streams::of(CLIP)?.audio.ok_or(Broken::Header)?.data)?;
        let mut samples = Vec::new();
        while let Some(frame) = audio.next_frame()? {
            samples.extend(frame);
        }
        Ok(samples)
    };
    for size in [977, 0x8000] {
        assert_eq!(in_pieces(&[size]).map(|(_, samples)| samples), whole(), "{size}");
    }
}

/// `stream` の映像と音の組。
fn packets(stream: &[u8]) -> Result<(Vec<Payload>, Vec<Payload>), Broken> {
    let mut splitter = Splitter::default();
    splitter.feed(stream)?;
    splitter.finish()?;
    Ok((splitter.take_video(), splitter.take_audio()))
}

/// 絵の時刻は組に書かれた時刻で、全体を渡しても組ごとに渡しても同じ。書かれた時刻は、見せる順の番号 `n` の絵なら 48003 + 3003 n。
#[test]
fn pictures_carry_the_times_of_their_packets() -> Result<(), Broken> {
    let (payloads, _) = packets(CLIP)?;
    let mut whole = Video::timed(&payloads)?;
    assert_eq!(whole.group_time(), Some(0x1000));
    let mut times = Vec::new();
    while let Some(picture) = whole.next_picture()? {
        times.push(picture.start.map(Ticks::count));
    }
    assert!(whole.leaves_pictures());
    assert_eq!(times.len(), 43);
    for (number, time) in (0_u64..).zip(&times) {
        assert!(time.is_none_or(|time| time == 48_003 + 3_003 * number), "{number}: {time:?}");
    }
    // 見せる順の 8 番目と 9 番目の絵は、前の絵と同じ組か、時刻の無い組で始まる。
    assert_eq!(times.iter().skip(7).take(4).map(Option::is_some).collect::<Vec<_>>(), [true, false, false, true]);
    // 初めの組だけで開き、残りを一つずつ渡す。
    let (first, rest) = payloads.split_first().ok_or(Broken::Cut)?;
    let mut video = Video::timed(std::slice::from_ref(first))?;
    let mut again = Vec::new();
    for payload in rest {
        video.feed(payload);
        while let Some(picture) = video.next_picture()? {
            again.push(picture.start.map(Ticks::count));
        }
    }
    assert_eq!(again, times);
    // 終わりの符号のあるストリームは、絵を残さない。
    let mut closed = Video::timed(&packets(COLOURS)?.0)?;
    while closed.next_picture()?.is_some() {}
    assert!(!closed.leaves_pictures());
    Ok(())
}

/// 終わりの時刻: 音は 58 フレーム (136359.18 単位) の後、絵は最後に見せる絵の始まり。
#[test]
fn the_sound_ends_after_its_last_frame() -> Result<(), Broken> {
    let (pictures, sounds) = packets(CLIP)?;
    let count = |time: Option<Ticks>| time.map(Ticks::count);
    assert_eq!(count(sound_end(&sounds)), Some(47_021 + 136_359));
    // 最後の組だけからも同じ。
    assert_eq!(count(sound_end(sounds.get(sounds.len().saturating_sub(1)..).unwrap_or_default())), Some(47_021 + 136_359));
    assert_eq!(count(sound_end(&[])), None);
    let rate = Video::timed(&pictures)?.sequence().rate;
    assert_eq!(count(last_shown(&pictures, rate)), Some(180_135));
    let (pictures, sounds) = packets(COLOURS)?;
    let rate = Video::timed(&pictures)?.sequence().rate;
    assert_eq!((count(last_shown(&pictures, rate)), sounds), (Some(45_000 + 29 * 3_000), Vec::new()));
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    /// 壊れたストリームと途中で切れたストリームは、拒むか短く終わり、止まらない・落ちない。
    #[test]
    fn broken_streams_are_refused_without_panicking(changes in prop::collection::vec((0_usize..12_000, any::<u8>()), 0..6), length in 0_usize..12_000) {
        let mut stream = CLIP.get(..length).unwrap_or_default().to_vec();
        for (at, value) in changes {
            if let Some(byte) = stream.get_mut(at) {
                *byte = value;
            }
        }
        let Ok(streams) = Streams::of(&stream) else { return Ok(()) };
        if let Some(Ok(mut video)) = streams.video.map(|video| Video::open(video.data)) {
            while let Ok(Some(_)) = video.next_frame() {}
        }
        if let Some(Ok(mut audio)) = streams.audio.map(|audio| Audio::open(audio.data)) {
            while let Ok(Some(_)) = audio.next_frame() {}
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(6))]
    /// どの大きさの列に区切って渡しても、復号した絵とその時刻も音も、全体を渡して復号したものと同じ。
    #[test]
    fn any_cuts_decode_to_the_same(sizes in prop::collection::vec(1_usize..9_000, 1..8)) {
        let sizes: Vec<usize> = sizes.into_iter().chain([4_096]).collect();
        prop_assert_eq!(in_pieces(&sizes), in_pieces(&[CLIP.len()]));
    }
}
