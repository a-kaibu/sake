//! 音声: Windows と比べるシナリオと、PCM の形式の確かめ。ホストへ渡す列は sake-host の試験。

#[cfg(test)]
mod audio {
    use sake::end::End;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_windows::Run;
    use sake::run::Options;
    use sake_winmm::device::{FormatError, Pcm, WaveFormat};

    /// 音声の縦断シナリオ (問い合わせ、開く・閉じる、準備、送る、一時停止と再開、位置、underrun、
    /// リセット、CALLBACK_EVENT・CALLBACK_WINDOW・CALLBACK_FUNCTION の通知) が、仮想の音声装置を
    /// 入れた Windows 実機の出力と同じ。
    #[test]
    fn the_audio_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(sake_testkit::AUDIO, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::AUDIO_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(sake_testkit::AUDIO_GOLDEN));
        assert!(host.stderr().is_empty());
    }

    #[test]
    fn formats_are_checked() {
        for (tag, channels, rate, bytes, block, bits) in [(2, 1, 8000, 16000, 2, 16), (1, 1, 8000, 16000, 3, 16), (1, 1, 8000, 8000, 2, 16), (1, 1, 8000, 24000, 3, 24), (1, 0, 8000, 0, 0, 16)] {
            assert_eq!(Pcm::new(WaveFormat { tag, channels, rate, avg: bytes, block, bits }), Err(FormatError::Bad), "{tag} {channels} {rate} {bytes} {block} {bits}");
        }
        assert!(matches!(Pcm::new(WaveFormat { tag: 1, channels: 6, rate: 8000, avg: 96000, block: 12, bits: 16 }), Err(FormatError::ManyChannels)));
        assert!(Pcm::new(WaveFormat { tag: 1, channels: 2, rate: 44100, avg: 176_400, block: 4, bits: 16 }).is_ok());
    }
}
