use super::{Movie, span};
use super::query::TimeFormat;
use kome::Duration;
use proptest::prelude::{ProptestConfig, prop};
use proptest::test_runner::{TestCaseError, TestRunner};
use proptest::{prop_assert, prop_assert_eq};
use sake_num::Clamped;
use sake_mpeg1::{Audio, Broken, Frame, Streams, Video};

const CLIP: &[u8] = include_bytes!("../../../../guest/mpegdec/clip.mpg");

/// 絵の 32 ビットの画素。
fn pixels(frame: &Frame) -> Vec<u8> {
    let mut out = Vec::new();
    frame.bgrx(&mut out);
    out
}

/// 復号器だけで得た全ての絵の画素と、全ての音のバイト。
fn decoded() -> Result<(Vec<Vec<u8>>, Vec<u8>), Broken> {
    let streams = Streams::of(CLIP)?;
    let (mut video, mut audio) = (Video::open(streams.video.ok_or(Broken::Header)?.data)?, Audio::open(streams.audio.ok_or(Broken::Header)?.data)?);
    let (mut pictures, mut sound) = (Vec::new(), Vec::new());
    while let Some(frame) = video.next_frame()? {
        pictures.push(pixels(&frame));
    }
    while let Some(samples) = audio.next_frame()? {
        sound.extend(samples.into_iter().flat_map(i16::to_le_bytes));
    }
    Ok((pictures, sound))
}

#[test]
fn spans_round_up() {
    assert_eq!((span(1, 3), span(3, 3), span(0, 3), span(5, 0)), (333_333_334, 1_000_000_000, 0, 0));
    assert_eq!(span(u64::MAX, 1), u64::MAX);
}

/// 言われた時刻ごとに進めると、全ての絵を順に、全ての音を途切れずに渡し、音と絵の両方が終わる時刻に終わる。
#[test]
fn a_movie_shows_every_picture_and_plays_every_sample() -> Result<(), Broken> {
    let mut movie = Movie::open(CLIP)?;
    assert_eq!((movie.size().width(), movie.size().height()), (160, 120));
    assert_eq!(movie.sound().map(|pcm| (pcm.rate(), pcm.channels(), pcm.bits())), Some((44_100, 2, 16)));
    let (mut pictures, mut sound, mut times) = (Vec::new(), Vec::new(), Vec::new());
    let mut at = Some(Duration::from_nanos(0));
    while let Some(now) = at {
        let step = movie.step(now)?;
        if let Some(picture) = step.picture {
            pictures.push(pixels(&picture));
            times.push(now.nanos());
        }
        sound.extend(step.sound);
        assert!(step.next.is_none_or(|next| next > now));
        at = step.next;
    }
    assert_eq!((pictures, sound), decoded()?);
    // 実機の映像と音の時刻の差 (guest/mpegdec.golden の clip: 映像 0x2aa4 マイクロ秒、音 5 マイクロ秒) と、30000/1001 枚の間隔。
    let measured: Vec<u64> = (0..43_u64).map(|at| at.saturating_mul(1_001_000_000_000) / 30_000).collect();
    let first = times.first().copied().unwrap_or(0);
    assert!((10_900_000..10_920_000).contains(&first), "{first}");
    assert!(times.iter().zip(&measured).all(|(time, measured)| time.abs_diff(first.saturating_add(*measured)) <= 1), "{times:?}");
    Ok(())
}

/// 遅れて進めると、途中の絵を飛ばして今の絵だけを見せる。音は、どの刻みで進めても同じ並びになる。
#[test]
fn late_steps_show_only_the_last_picture() -> Result<(), String> {
    let (pictures, whole) = decoded().map_err(|broken| format!("{broken:?}"))?;
    let fresh = Movie::open(CLIP).map_err(|broken| format!("{broken:?}"))?;
    let mut runner = TestRunner::new(ProptestConfig::with_cases(24));
    let check = |steps: Vec<u64>| {
        let fail = |broken: Broken| TestCaseError::fail(format!("{broken:?}"));
        let mut movie = fresh.clone();
        let (mut now, mut sound, mut last) = (0_u64, Vec::new(), None);
        for step in steps {
            now = now.saturating_add(step);
            let result = movie.step(Duration::from_nanos(now)).map_err(fail)?;
            sound.extend(result.sound);
            if let Some(picture) = result.picture {
                let shown = pixels(&picture);
                let at = pictures.iter().position(|other| *other == shown);
                prop_assert!(at.is_some() && at > last);
                last = at;
            }
            prop_assert!(whole.starts_with(&sound));
            let elapsed = (now.saturating_mul(44_100) / 1_000_000_000).saturating_mul(4);
            prop_assert_eq!(u64::clamped(sound.len()), elapsed.min(u64::clamped(whole.len())));
        }
        Ok(())
    };
    runner.run(&prop::collection::vec(0_u64..400_000_000, 1..12), check).map_err(|error| error.to_string())
}

proptest::proptest! {
    /// 次の時刻までの時間は、足すと次の時刻になるか、過ぎていれば 0。
    #[test]
    fn a_step_waits_until_the_next_one(at: u64, next: Option<u64>, now: u64) {
        let step = super::Step { picture: None, sound: Vec::new(), next: next.map(Duration::from_nanos) };
        let wait = step.wait(Duration::from_nanos(at)).map(kome::Duration::nanos);
        proptest::prop_assert_eq!(wait, next.map(|next| next.saturating_sub(at)));
        let wake = step.wake(Duration::from_nanos(at), kome::Instant::from_nanos(now)).map(|wake| wake.map(kome::Instant::nanos));
        proptest::prop_assert_eq!(wake, wait.map_or(Ok(None), |wait| now.checked_add(wait).map(Some).ok_or(super::ClockEnd)));
    }
}

#[test]
fn positions_count_the_pictures() -> Result<(), Broken> {
    let movie = Movie::open(CLIP)?;
    assert_eq!(movie.frames(), 45);
    let at = |nanos| movie.frame_at(Duration::from_nanos(nanos));
    // 最初の絵は 10911112 ns (guest/mciset.golden の位置の区切り)。
    assert_eq!((at(0), at(44_277_778), at(44_277_779), at(1_000_000_000), at(u64::MAX)), (0, 0, 1, 29, 45));
    let millisecond = |nanos| movie.millisecond_at(Duration::from_nanos(nanos));
    assert_eq!((movie.milliseconds(), millisecond(0), millisecond(675_900_000), millisecond(1_515_000_000), millisecond(u64::MAX)), (1516, 0, 675, 1515, 1516));
    let stops = [TimeFormat::Milliseconds, TimeFormat::Frames].map(|format| movie.stop_at(format));
    assert_eq!(stops.map(|at| (movie.frame_at(at), movie.millisecond_at(at))), [(45, 1516), (45, 1512)]);
    Ok(())
}

/// コマの番号は時刻とともに増え、絵の数を越えない。
#[test]
fn frame_numbers_grow_up_to_the_length() -> Result<(), String> {
    let movie = Movie::open(CLIP).map_err(|broken| format!("{broken:?}"))?;
    let check = |(early, late): (u64, u64)| {
        let (first, second) = (movie.frame_at(Duration::from_nanos(early)), movie.frame_at(Duration::from_nanos(early.saturating_add(late))));
        prop_assert!(first <= second && second <= movie.frames());
        for format in [TimeFormat::Frames, TimeFormat::Milliseconds] {
            let stop = movie.stop_at(format);
            prop_assert_eq!(movie.frame_at(stop), movie.frames());
        }
        prop_assert!(movie.millisecond_at(Duration::from_nanos(early)) <= movie.milliseconds());
        Ok(())
    };
    TestRunner::default().run(&(proptest::num::u64::ANY, proptest::num::u64::ANY), check).map_err(|error| error.to_string())
}
