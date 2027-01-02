//! ホストへ渡した出力のうち、渡した後も続いているもの。保存を開いたホストは前の出力を受け取っていないので、続きに要るものをもう一度渡す。

use sake_kernel32_core::counts::Tally;
use sake_kernel32_core::counts::Since;
use sake_ordered::BTreeMap;

use kome::Instant;
use sake_save::Save;

mod live;

use self::live::Live;
use sake_host::{Output, Page, PagePlace, PageView, Sound, SoundFormat, SoundSpeed, SoundStream};

/// 開いている音の流れと HTML の部品、音の大きさ。画面は互換層のウィンドウの面が持つ。
#[derive(Debug, Default, PartialEq, Eq, Save)]
pub struct Standing {
    streams: BTreeMap<SoundStream, Stream>,
    /// 流れごとの左右の音の大きさ (変えていなければ無い)。
    gains: BTreeMap<SoundStream, (u16, u16)>,
    /// 左右の音の大きさ (変えていなければ `None`)。
    volume: Option<(u16, u16)>,
    /// 終端の音量の左右の倍率 (変えていなければ無い)。
    loudness: Option<(u32, u32)>,
    pages: BTreeMap<PageView, Opened>,
}

/// 開いている音の流れ。
#[derive(Debug, PartialEq, Eq, Save)]
enum Stream {
    /// サンプルを受ける流れ。
    Samples(SoundFormat, SoundSpeed),
    /// 鳴っている MIDI の音楽: 鳴らし始めた時刻、鳴らし始めた所、中身。
    Music(Instant, kome::Duration, Vec<u8>),
    /// MIDI の装置から送るメッセージの流れ。
    Midi(Live),
}

/// 開いている HTML の部品。
#[derive(Debug, PartialEq, Eq, Save)]
struct Opened {
    place: PagePlace,
    /// 読み込んだ時刻と文書。
    loaded: Option<(Instant, Vec<u8>)>,
}

impl Standing {
    /// 出力 `output` を渡した。
    pub fn note(&mut self, output: &Output) {
        match output {
            Output::Frame(_) | Output::Border(_) | Output::Sound(Sound::Play { .. }) => {}
            Output::Sound(Sound::Open { stream, format }) => {
                self.streams.insert(*stream, Stream::Samples(*format, SoundSpeed::NORMAL));
            }
            Output::Sound(Sound::Music { stream, at, from, file }) => {
                self.streams.insert(*stream, Stream::Music(*at, *from, file.clone()));
            }
            Output::Sound(Sound::Midi { stream, bytes, .. }) => {
                if !self.streams.contains_key(stream) {
                    self.streams.insert(*stream, Stream::Midi(Live::default()));
                }
                if let Some(Stream::Midi(live)) = self.streams.get_mut(stream) {
                    live.note(bytes);
                }
            }
            Output::Sound(Sound::Gain { stream, left, right }) => {
                self.gains.insert(*stream, (*left, *right));
            }
            Output::Sound(Sound::Speed { stream, speed }) => {
                if let Some(Stream::Samples(_, now)) = self.streams.get_mut(stream) {
                    *now = *speed;
                }
            }
            Output::Sound(Sound::Close { stream }) => {
                self.streams.remove(stream);
                self.gains.remove(stream);
            }
            Output::Sound(Sound::Volume { left, right }) => self.volume = Some((*left, *right)),
            Output::Sound(Sound::Loudness { left, right }) => self.loudness = Some((*left, *right)),
            Output::Page(Page::Open { view, place }) => {
                self.pages.insert(*view, Opened { place: *place, loaded: None });
            }
            Output::Page(Page::Place { view, place }) => {
                if let Some(page) = self.pages.get_mut(view) {
                    page.place = *place;
                }
            }
            Output::Page(Page::Load { view, at, html }) => {
                if let Some(page) = self.pages.get_mut(view) {
                    page.loaded = Some((*at, html.clone()));
                }
            }
            Output::Page(Page::Close { view }) => {
                self.pages.remove(view);
            }
        }
    }

    /// 時刻 `now` から続けるホストへ渡す出力。鳴っている音楽は、`now` に鳴っている所から鳴らす。
    #[must_use]
    pub fn again(&self, now: Instant) -> Vec<Output> {
        let mut outputs = Vec::new();
        if let Some((left, right)) = self.volume {
            outputs.push(Output::Sound(Sound::Volume { left, right }));
        }
        if let Some((left, right)) = self.loudness {
            outputs.push(Output::Sound(Sound::Loudness { left, right }));
        }
        for (&stream, playing) in &self.streams {
            match playing {
                Stream::Midi(live) => {
                    for bytes in live.messages() {
                        outputs.push(Output::Sound(Sound::Midi { stream, at: now, bytes }));
                    }
                }
                Stream::Samples(format, speed) => {
                    outputs.push(Output::Sound(Sound::Open { stream, format: *format }));
                    if *speed != SoundSpeed::NORMAL {
                        outputs.push(Output::Sound(Sound::Speed { stream, speed: *speed }));
                    }
                }
                Stream::Music(at, from, file) => {
                    let played = Since { from: at.nanos(), to: now.nanos() }.passed();
                    let from = kome::Duration::from_nanos(Tally { sum: from.nanos(), more: played }.total());
                    outputs.push(Output::Sound(Sound::Music { stream, at: now, from, file: file.clone() }));
                }
            }
        }
        for (&stream, &(left, right)) in &self.gains {
            outputs.push(Output::Sound(Sound::Gain { stream, left, right }));
        }
        for (&view, page) in &self.pages {
            outputs.push(Output::Page(Page::Open { view, place: page.place }));
            if let Some((at, html)) = &page.loaded {
                outputs.push(Output::Page(Page::Load { view, at: *at, html: html.clone() }));
            }
        }
        outputs
    }
}

#[cfg(test)]
mod tests {
    use kome::Duration;
    use proptest::prelude::*;
    use sake_save::{read, write};

    use super::*;
    use sake_host::SoundSample;

    const PLACE: PagePlace = PagePlace { left: 1, top: 2, width: 3, height: 4, shown: true };

    fn at(seconds: u64) -> Instant {
        Instant::from_nanos(seconds.saturating_mul(1_000_000_000))
    }

    /// 閉じたものは残らず、続いているものは最後の様子で、鳴っている音楽は経った時間だけ先から出し直す。
    #[test]
    fn what_goes_on_is_told_again() {
        let (samples, music, closed) = (SoundStream(1), SoundStream(2), SoundStream(3));
        let (page, gone) = (PageView(4), PageView(5));
        let format = SoundFormat { rate: 44_100, channels: 2, sample: SoundSample::Signed16 };
        let speed = SoundSpeed::new(1.5).unwrap_or(SoundSpeed::NORMAL);
        let moved = PagePlace { left: 9, ..PLACE };
        let song = Sound::Music { stream: music, at: at(3), from: Duration::from_nanos(5), file: vec![7] };
        let mut standing = Standing::default();
        for output in [
            Output::Sound(Sound::Open { stream: samples, format }),
            Output::Sound(Sound::Open { stream: closed, format }),
            Output::Sound(Sound::Speed { stream: samples, speed }),
            Output::Sound(Sound::Play { stream: samples, at: at(1), bytes: vec![1, 2] }),
            Output::Sound(Sound::Close { stream: closed }),
            Output::Sound(song),
            Output::Sound(Sound::Volume { left: 10, right: 20 }),
            Output::Sound(Sound::Loudness { left: 30, right: 40 }),
            Output::Page(Page::Open { view: page, place: PLACE }),
            Output::Page(Page::Open { view: gone, place: PLACE }),
            Output::Page(Page::Load { view: page, at: at(2), html: vec![8] }),
            Output::Page(Page::Place { view: page, place: moved }),
            Output::Page(Page::Close { view: gone }),
        ] {
            standing.note(&output);
        }
        assert_eq!(read::<Standing>(&write(&standing)).as_ref(), Ok(&standing));
        let again = standing.again(at(4));
        assert_eq!(
            again,
            [
                Output::Sound(Sound::Volume { left: 10, right: 20 }),
                Output::Sound(Sound::Loudness { left: 30, right: 40 }),
                Output::Sound(Sound::Open { stream: samples, format }),
                Output::Sound(Sound::Speed { stream: samples, speed }),
                Output::Sound(Sound::Music { stream: music, at: at(4), from: Duration::from_nanos(1_000_000_005), file: vec![7] }),
                Output::Page(Page::Open { view: page, place: moved }),
                Output::Page(Page::Load { view: page, at: at(2), html: vec![8] }),
            ]
        );
        // 出し直した出力から数えても、同じものが続いている。
        let mut opened = Standing::default();
        for output in &again {
            opened.note(output);
        }
        assert_eq!(opened.again(at(4)), again);
    }

    /// 三つの流れと三つの部品への、続いているものに関わる出力。
    fn output() -> impl Strategy<Value = Output> {
        let stream = || (0u32..3).prop_map(SoundStream);
        let view = || (0u32..3).prop_map(PageView);
        let time = || (0u64..9).prop_map(at);
        let place = || any::<i16>().prop_map(|left| PagePlace { left: left.into(), ..PLACE });
        let bytes = || prop::collection::vec(any::<u8>(), 0..3);
        let format = prop::sample::select(vec![SoundSample::Unsigned8, SoundSample::Signed16, SoundSample::Float32]).prop_map(|sample| SoundFormat { rate: 8000, channels: 1, sample });
        let speed = (1u8..5).prop_filter_map("速さ", |speed| SoundSpeed::new(f32::from(speed)));
        let sound = prop_oneof![
            (stream(), format).prop_map(|(stream, format)| Sound::Open { stream, format }),
            (stream(), time(), bytes()).prop_map(|(stream, at, bytes)| Sound::Play { stream, at, bytes }),
            (stream(), time(), (0u64..9).prop_map(Duration::from_nanos), bytes()).prop_map(|(stream, at, from, file)| Sound::Music { stream, at, from, file }),
            (stream(), speed).prop_map(|(stream, speed)| Sound::Speed { stream, speed }),
            stream().prop_map(|stream| Sound::Close { stream }),
            (any::<u16>(), any::<u16>()).prop_map(|(left, right)| Sound::Volume { left, right }),
            (any::<u32>(), any::<u32>()).prop_map(|(left, right)| Sound::Loudness { left, right }),
        ];
        let page = prop_oneof![
            (view(), place()).prop_map(|(view, place)| Page::Open { view, place }),
            (view(), place()).prop_map(|(view, place)| Page::Place { view, place }),
            (view(), time(), bytes()).prop_map(|(view, at, html)| Page::Load { view, at, html }),
            view().prop_map(|view| Page::Close { view }),
        ];
        prop_oneof![sound.prop_map(Output::Sound), page.prop_map(Output::Page)]
    }

    proptest! {
        /// どの順で渡した出力の後でも、出し直した出力だけを受け取ったホストは同じものを続け、保存しても変わらない。
        /// 閉じたものは出し直さない。
        #[test]
        fn a_new_host_goes_on_with_the_same(outputs in prop::collection::vec(output(), 0..24)) {
            let mut standing = Standing::default();
            for output in &outputs {
                standing.note(output);
            }
            let reopened = read::<Standing>(&write(&standing));
            prop_assert_eq!(reopened.as_ref(), Ok(&standing));
            let again = standing.again(at(9));
            let mut opened = Standing::default();
            for output in &again {
                opened.note(output);
            }
            prop_assert_eq!(&opened.again(at(9)), &again);
            for number in 0..3 {
                let last = outputs.iter().rev().find_map(|output| match output {
                    Output::Sound(Sound::Open { stream, .. } | Sound::Music { stream, .. }) if stream.0 == number => Some(true),
                    Output::Sound(Sound::Close { stream }) if stream.0 == number => Some(false),
                    Output::Sound(_) | Output::Page(_) | Output::Frame(_) | Output::Border(_) => None,
                });
                let told = again.iter().any(|output| matches!(output, Output::Sound(Sound::Open { stream, .. } | Sound::Music { stream, .. }) if stream.0 == number));
                prop_assert_eq!(told, last == Some(true));
            }
        }
    }
}
