//! ホストへ渡した出力のうち、渡した後も続いているもの。保存を開いたホストは前の出力を受け取っていないので、続きに要るものをもう一度渡す。

use sake_kernel32_core::counts::Tally;
use sake_kernel32_core::counts::Since;
use sake_ordered::BTreeMap;

use kome::Instant;
use sake_save::Save;

use crate::host::{Output, Page, PagePlace, PageView, Sound, SoundFormat, SoundSpeed, SoundStream};

/// 開いている音の流れと HTML の部品、音の大きさ。画面は互換層のウィンドウの面が持つ。
#[derive(Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Standing {
    #[save(1)]
    streams: BTreeMap<SoundStream, Stream>,
    /// 左右の音の大きさ (変えていなければ `None`)。
    #[save(2)]
    volume: Option<(u16, u16)>,
    #[save(3)]
    pages: BTreeMap<PageView, Opened>,
}

/// 開いている音の流れ。
#[derive(Debug, PartialEq, Eq, Save)]
enum Stream {
    /// サンプルを受ける流れ。
    #[save(1)]
    Samples(#[save(1)] SoundFormat, #[save(2)] SoundSpeed),
    /// 鳴っている MIDI の音楽: 鳴らし始めた時刻、鳴らし始めた所、中身。
    #[save(2)]
    Music(#[save(1)] Instant, #[save(2)] kome::Duration, #[save(3)] Vec<u8>),
}

/// 開いている HTML の部品。
#[derive(Debug, PartialEq, Eq, Save)]
struct Opened {
    #[save(1)]
    place: PagePlace,
    /// 読み込んだ時刻と文書。
    #[save(2)]
    loaded: Option<(Instant, Vec<u8>)>,
}

impl Standing {
    /// 出力 `output` を渡した。
    pub(super) fn note(&mut self, output: &Output) {
        match output {
            Output::Frame(_) | Output::Border(_) | Output::Sound(Sound::Play { .. }) => {}
            Output::Sound(Sound::Open { stream, format }) => {
                self.streams.insert(*stream, Stream::Samples(*format, SoundSpeed::NORMAL));
            }
            Output::Sound(Sound::Music { stream, at, from, file }) => {
                self.streams.insert(*stream, Stream::Music(*at, *from, file.clone()));
            }
            Output::Sound(Sound::Speed { stream, speed }) => {
                if let Some(Stream::Samples(_, now)) = self.streams.get_mut(stream) {
                    *now = *speed;
                }
            }
            Output::Sound(Sound::Close { stream }) => {
                self.streams.remove(stream);
            }
            Output::Sound(Sound::Volume { left, right }) => self.volume = Some((*left, *right)),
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
    pub(super) fn again(&self, now: Instant) -> Vec<Output> {
        let mut outputs = Vec::new();
        if let Some((left, right)) = self.volume {
            outputs.push(Output::Sound(Sound::Volume { left, right }));
        }
        for (&stream, playing) in &self.streams {
            match playing {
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
    use sake_save::{read, write};

    use super::*;
    use crate::host::SoundSample;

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
}
