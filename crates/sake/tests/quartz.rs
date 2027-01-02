//! DirectShow のフィルタグラフが鳴らす音楽 (sake_quartz): ゲストから見えない、ホストへ渡す音の列。

#[cfg(test)]
mod quartz {
    use sake::end::End;
    use sake::host::Sound;
    use sake::run::Options;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_windows::Run;

    /// 渡した音を短く書く: 鳴らし始めの所 (0.1 秒) とファイルのバイト数、または閉じる。
    fn heard(sounds: &[Sound]) -> Vec<String> {
        let mut playing = None;
        sounds
            .iter()
            .map(|sound| match sound {
                Sound::Music { stream, from, file, .. } => {
                    assert_ne!(playing.replace(*stream), Some(*stream), "閉じる前に同じ流れを鳴らさない");
                    assert!(file.starts_with(b"MThd") || file.starts_with(b"RIFF"));
                    format!("{} {}", from.nanos().div_euclid(100_000_000), file.len())
                }
                Sound::Close { stream } => {
                    assert_eq!(playing.take(), Some(*stream), "鳴っている流れだけを閉じる");
                    "close".to_owned()
                }
                Sound::Open { .. } | Sound::Play { .. } => panic!("標本は渡さない"),
                Sound::Volume { .. } | Sound::Loudness { .. } | Sound::Midi { .. } | Sound::Gain { .. } => panic!("音量を変えるゲストではない"),
                Sound::Speed { stream, .. } => panic!("速さを変えるゲストではない: {stream:?}"),
            })
            .collect()
    }

    /// 再生はファイルの全体と鳴らし始める所をホストへ渡し、鳴っている途中の停止・一時停止・解放だけが流れを閉じる。
    /// 終わりからの再生と長さの無い曲は何も渡さない。
    #[test]
    fn a_song_goes_to_the_host() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(sake_testkit::GRAPHMIDI, Options::default());
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::GRAPHMIDI_EXIT, exception: None });
        let expected = [
            // 測る前の、音源を読み込ませる再生。
            "0 31",
            // [playing]: 終わりまで。後の二度の再生は終わりから。
            "0 31",
            // [middle]: 止めて初めから、一時停止して続きから、鳴らしたままの解放。
            "0 36", "close", "0 36", "0 36", "close", "3 36", "0 36", "close",
            // [kinds]: RIFF に包んだ曲。
            "0 52",
            // [queued]: 鳴らしたままの解放。
            "0 36", "close",
        ];
        assert_eq!(heard(&host.sounds()), expected);
    }
}
