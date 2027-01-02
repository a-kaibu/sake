//! waveOut で変えた音の大きさが、変わるたびに一度だけホストへ届く。

#[cfg(test)]
mod volume {
    use sake::host::Sound;
    use sake::run::Options;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_testkit::{WAVEINFO, WAVEINFO_GOLDEN};
    use sake_windows::Run;

    /// golden の行の `name=0x…` の値。
    fn field(line: &str, name: &str) -> Option<u32> {
        let (_, rest) = line.rsplit_once(name)?;
        u32::from_str_radix(rest.strip_prefix("=0x")?.get(..8)?, 16).ok()
    }

    /// Windows 実機で成功した waveOutSetVolume の大きさと、ミキサーで変えた後に読んだ大きさの、前と違うものだけが、左 (下の 16 ビット) と右の組で順に届く。
    #[test]
    fn the_volume_reaches_the_host_once_per_change() {
        let golden = String::from_utf8_lossy(WAVEINFO_GOLDEN).into_owned();
        let mut asked: Vec<u32> = vec![u32::MAX];
        for line in golden.lines().filter(|line| line.split_once('=').is_some_and(|(_, rest)| rest.starts_with("0x00000000"))) {
            asked.extend(field(line, " asked").or_else(|| field(line, " volume")));
        }
        asked.dedup();
        let mut host = FakeHost::new(Behavior::default());
        host.run(WAVEINFO, Options::default());
        let heard: Vec<u32> = host
            .sounds()
            .iter()
            .filter_map(|sound| match sound {
                Sound::Volume { left, right } => Some(u32::from(*left) | u32::from(*right) << 16),
                Sound::Open { .. } | Sound::Play { .. } | Sound::Music { .. } | Sound::Speed { .. } | Sound::Close { .. } | Sound::Loudness { .. } | Sound::Midi { .. } | Sound::Gain { .. } => None,
            })
            .collect();
        assert!(heard.len() > 20);
        assert_eq!(Some(heard.as_slice()), asked.get(1..));
    }
}
