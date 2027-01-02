//! MCI の WAVE の装置が、音の装置の無い機械で断る順と、ホストへ渡す音。

#[cfg(test)]
mod mciwave {
    use sake::host::{Sound, SoundStream};
    use sake::run::{CodePage, Options, Speakers};
    use sake_host_fake::{Behavior, FakeHost};
    use sake_testkit::MCIWAVE;
    use sake_windows::Run;

    /// 音の装置の無い Windows 実機 (GitHub の runner) の行。開くのは、無いファイル・知らない種類を調べた後で MCIERR_WAVE_OUTPUTSUNSUITABLE。
    /// 開いていない別名への命令は、初めてのものだけが最後のエラーを 0 にする (その前の失敗した open は数えない)。
    const MEASURED: [&str; 19] = [
        "[open mciwave1.wav type waveaudio alias se] result=0x00000146 error=0x00000000 answer=",
        "[status se length] result=0x00000107 error=0x00000000 answer=",
        "[status se position] result=0x00000107 error=0x000004d2 answer=",
        "[set se time format frames] result=0x00000107 error=0x000004d2 answer=",
        "[play se from 0 notify] result=0x0000012c error=0x000004d2 answer=",
        "[stop long notify] result=0x0000012c error=0x000004d2 answer=",
        "[play se repeat] result=0x00000107 error=0x000004d2 answer=",
        "[play] result=0x00000124 error=0x000004d2 answer=",
        "W[open mciwave2.wav type waveaudio alias second] result=0x00000146 error=0x00000000 answer= ends=0...................",
        "id.first=0x00000000 error=0x000004d2",
        "id.all=0xffffffff error=0x000004d2",
        "play.null=0x00000101 error=0x000004d2",
        "[open missing.wav type waveaudio alias gone] result=0x00000113 error=0x00000000 answer=",
        "[play mciwave1.wav wait] result=0x00000146 error=0x000004d2 answer=",
        "[status mciwave1.wav length] result=0x00000146 error=0x000004d2 answer=",
        "[close mciwave1.wav] result=0x00000107 error=0x000004d2 answer=",
        "[close all] result=0x00000000 error=0x000004d2 answer=",
        "[open waveaudio alias empty] result=0x00000000 error=0x00000000 answer=1",
        "[status empty length] result=0x00000112 error=0x00000000 answer=",
    ];

    /// 音の装置の無い機械で、Windows 実機の行がこの順に全て現れる。
    #[test]
    fn a_machine_without_speakers_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let run = host.run(MCIWAVE, Options { speakers: Speakers::None, code_page: CodePage::Western, ..Options::default() });
        let text = String::from_utf8_lossy(host.stdout()).into_owned();
        let mut lines = text.lines();
        for row in MEASURED {
            assert!(lines.any(|line| line == row), "{row}\n{:?}\n{text}", run.end);
        }
    }

    /// 鳴らした音は、流れごとに開いてから届き、終わりまでの再生は WAVE のファイルの全体を渡す。
    #[test]
    fn a_whole_play_reaches_the_host() {
        let mut host = FakeHost::new(Behavior::default());
        host.run(MCIWAVE, Options { code_page: CodePage::Western, ..Options::default() });
        let mut open = sake_ordered::BTreeSet::new();
        let mut plays: Vec<(SoundStream, usize)> = Vec::new();
        for sound in host.sounds() {
            match sound {
                Sound::Open { stream, .. } => {
                    assert!(open.insert(stream.0), "二度開いた流れ {stream:?}");
                    plays.push((stream, 0));
                }
                Sound::Play { stream, bytes, .. } => {
                    assert!(open.contains(&stream.0), "開いていない流れ {stream:?}");
                    let last = plays.iter_mut().rev().find(|(known, _)| *known == stream).unwrap();
                    last.1 += bytes.len();
                }
                Sound::Close { stream } => assert!(open.remove(&stream.0), "開いていない流れを閉じた {stream:?}"),
                Sound::Volume { .. } | Sound::Loudness { .. } | Sound::Midi { .. } | Sound::Gain { .. } => {}
                Sound::Speed { stream, .. } => panic!("waveaudio は速さを変えない: {stream:?}"),
                Sound::Music { stream, .. } => panic!("waveaudio は音楽のファイルを渡さない: {stream:?}"),
            }
        }
        assert_eq!(plays.first(), Some(&(SoundStream(2), 2000)));
        assert!(plays.contains(&(SoundStream(18), 8000)));
        assert!(open.is_empty());
    }
}
