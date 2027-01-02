//! DirectSound (guest/dsound.c と sake_dsound)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/dsound.golden) と同じ。

#[cfg(test)]
mod dsound {
    use sake_ordered::BTreeMap;

    use sake::end::End;
    use sake::host::{Sound, SoundSample};
    use sake_host_fake::{Behavior, FakeHost};
    use sake::run::Options;
    use sake_testkit::{DSOUND, DSOUND_EXIT, DSOUND_GOLDEN};
    use sake_windows::Run;

    #[test]
    fn the_dsound_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(DSOUND, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DSOUND_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DSOUND_GOLDEN));
        assert!(host.stderr().is_empty());

        // 実機の戻り値だけでは、無音のまま状態ビットだけを進める実装も通ってしまう。
        let mut streams = BTreeMap::new();
        let mut natural = false;
        for sound in host.sounds() {
            match sound {
                Sound::Open { stream, format } => {
                    assert_eq!((format.channels, format.sample), (2, SoundSample::Signed16));
                    assert!(streams.insert(stream.0, (format.rate, 0usize)).is_none());
                }
                Sound::Play { stream, bytes, .. } => {
                    assert!(!bytes.is_empty());
                    assert_eq!(bytes.len() % 4, 0);
                    streams.get_mut(&stream.0).expect("再生前に開く").1 += bytes.len();
                }
                Sound::Music { stream, .. } => panic!("DirectSound は音楽のファイルを渡さない: {stream:?}"),
                Sound::Volume { .. } | Sound::Loudness { .. } | Sound::Midi { .. } | Sound::Gain { .. } => panic!("音量を変えるゲストではない"),
                Sound::Speed { stream, .. } => panic!("速さを変えるゲストではない: {stream:?}"),
                Sound::Close { stream } => {
                    let (rate, bytes) = streams.remove(&stream.0).expect("一度だけ閉じる");
                    natural |= rate == 44_100 && bytes == 1_764;
                }
            }
        }
        assert!(natural, "10 ms の二次バッファを終端まで出力する");
        assert!(streams.is_empty());
    }
}
