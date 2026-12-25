//! XAudio2 がホストへ渡す音を、Windows が混ぜた標本 (guest/xaudiomix.golden) と比べる。

#[cfg(test)]
mod xaudio2 {
    use sake_ordered::BTreeMap;

    use sake::end::End;
    use sake::host::{Sound, SoundFormat, SoundSample, SoundSpeed};
    use sake::run::Options;
    use sake_windows::Run;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_num::{Clamped, host_len};
    use sake_testkit::{XAUDIOADPCM_GOLDEN, XAUDIOADPLAY, XAUDIOADPLAY_EXIT, XAUDIOADPLAY_GOLDEN, XAUDIOBUS, XAUDIOBUS_EXIT, XAUDIOBUS_GOLDEN, XAUDIOBUSTAIL, XAUDIOBUSTAIL_EXIT, XAUDIOBUSTAIL_GOLDEN, XAUDIOSUB_GOLDEN, XAUDIOFILTAIL, XAUDIOFILTAIL_EXIT, XAUDIOFILTAIL_GOLDEN, XAUDIOFILTER, XAUDIOFILTER_EXIT, XAUDIOFILTER_GOLDEN, XAUDIOFMIX_GOLDEN, XAUDIOMIX_GOLDEN, XAUDIOTAIL, XAUDIOTAIL_EXIT, XAUDIOTAIL_GOLDEN, XAUDIOTONE, XAUDIOTONE_EXIT, XAUDIOTONE_GOLDEN};

    /// 場面の拍の数 (guest/xaudiomix.h の PASSES)。
    const PASSES: usize = 7;
    /// 渡った初めの音が、書いた拍の何番目から始まるかの候補。負の値は、書き始めより前の拍の音。
    const SHIFTS: std::ops::RangeInclusive<isize> = -30..=5;
    /// Windows が混ぜた一つの場面。
    struct Scene {
        name: String,
        frames: usize,
        /// 二拍目の初めから数えた番号と、左右の標本。
        samples: Vec<(usize, [f32; 2])>,
    }

    /// ホストへ渡った、拍ごとの音。
    struct Piece {
        at: u64,
        format: SoundFormat,
        speed: SoundSpeed,
        samples: Vec<[f32; 2]>,
    }

    fn hex(text: &str) -> u32 {
        u32::from_str_radix(text.trim_start_matches("0x"), 16).expect("16 進の数")
    }

    fn scenes(golden: &[u8]) -> Vec<Scene> {
        let mut scenes: Vec<Scene> = Vec::new();
        for line in String::from_utf8_lossy(golden).lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                ["==", name, frames] => scenes.push(Scene { name: (*name).to_owned(), frames: host_len(hex(frames.trim_start_matches("frames="))), samples: Vec::new() }),
                [index, left, right] => {
                    let sample = [f32::from_bits(hex(left)), f32::from_bits(hex(right))];
                    scenes.last_mut().expect("場面の名前が先").samples.push((host_len(hex(index)), sample));
                }
                _ => {}
            }
        }
        scenes
    }

    /// 音を場面ごとに分けて、鳴らし終わる時刻の順に返す。場面は声を全て壊して終わるので、開いている流れが無くなった所が場面の区切り。
    fn scenes_played(sounds: &[Sound]) -> Vec<Vec<Piece>> {
        let mut open = BTreeMap::new();
        let mut groups = Vec::new();
        let mut pieces = Vec::new();
        for sound in sounds {
            match sound {
                Sound::Open { stream, format } => {
                    assert_eq!((format.channels, format.sample), (2, SoundSample::Float32));
                    assert!(open.insert(stream.0, (*format, SoundSpeed::NORMAL)).is_none(), "閉じてから開く");
                }
                Sound::Speed { stream, speed } => open.get_mut(&stream.0).expect("開いてから速さを変える").1 = *speed,
                Sound::Play { stream, at, bytes } => {
                    let (format, speed) = open.get(&stream.0).copied().unwrap();
                    let number = |bytes: &[u8]| f32::from_le_bytes(bytes.try_into().expect("4 バイト"));
                    let samples = bytes.as_chunks::<8>().0.iter().map(|frame| [number(&frame[..4]), number(&frame[4..])]).collect();
                    pieces.push(Piece { at: at.nanos(), format, speed, samples });
                }
                Sound::Close { stream } => {
                    assert!(open.remove(&stream.0).is_some(), "一度だけ閉じる");
                    if open.is_empty() {
                        groups.push(std::mem::take(&mut pieces));
                    }
                }
                Sound::Music { .. } | Sound::Volume { .. } => panic!("XAudio2 は使わない"),
            }
        }
        assert!(open.is_empty(), "終わりには全て閉じている");
        groups
    }

    /// 場面の、二拍目の初めから数えた番号 `index` の標本。
    fn measured(scene: &Scene, index: usize) -> [f32; 2] {
        scene.samples.iter().take_while(|(at, _)| *at <= index).last().expect("初めの標本がある").1
    }

    /// ゲストを走らせて、場面ごとに分けた音を返す。
    fn played(exe: &[u8], exit: u32, golden: &[u8]) -> Vec<Vec<Piece>> {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(exe, Options::default());
        assert_eq!(outcome.end, End::Exited { code: exit, exception: None });
        assert_eq!(String::from_utf8_lossy(host.stdout()), String::from_utf8_lossy(golden));

        scenes_played(&host.sounds())
    }

    /// 全ての場面で、拍ごとに渡した流れを足すと Windows の混ぜた標本になる。周波数の違う流れは、同じ時の標本を、変換の一標本の
    /// 遅れを見込んで比べる。
    #[test]
    fn the_mix_matches_windows() {
        let mut groups = played(XAUDIOTONE, XAUDIOTONE_EXIT, XAUDIOTONE_GOLDEN);
        groups.extend(played(XAUDIOTAIL, XAUDIOTAIL_EXIT, XAUDIOTAIL_GOLDEN));
        let scenes = scenes(XAUDIOMIX_GOLDEN);
        assert_eq!(groups.len(), scenes.len());
        for (scene, group) in scenes.iter().zip(&groups) {
            let quantum = scene.frames / PASSES;
            // 拍の長さのナノ秒の 3 倍。1024 標本の拍 (long) は 64/3 ミリ秒。
            let period = if scene.name.starts_with("long") { 64_000_000 } else { 30_000_000 };
            // 止める場面は、書き終えた 3 拍目から止めるまでに、書かない拍が挟まることがある。
            let extra = if scene.name.starts_with("halt") { 0..=2 } else { 0..=0 };
            // Windows は鳴る声が無い拍も無音として書くが、sake はその拍の音を渡さない。場面の拍を数え始める前から鳴っている声もある。
            // 渡った音が何拍目から始まるかは音だけでは分からないので、書いた拍の全てが一致する始まりがあることを確かめる。
            let mut first_wrong = None;
            let matched = extra.flat_map(|skipped| SHIFTS.map(move |shift| (skipped, shift))).any(|(skipped, shift)| {
                differs(scene, group, quantum, period, skipped, shift).map_err(|why| first_wrong.get_or_insert(why).len()).is_ok()
            });
            assert!(matched, "{first_wrong:?}");
        }
    }

    /// 場面の標本を、ホストへ渡った音と比べる。`skipped` は 3 拍目の後に挟まった、Windows が書かなかった拍の数。
    fn differs(scene: &Scene, group: &[Piece], quantum: usize, period: u32, skipped: u64, shift: isize) -> Result<(), String> {
        let number = |value: usize| f64::from(u32::try_from(value).expect("場面の中の番号"));
        let rate = number(quantum) * (3e9 / f64::from(period));
        let mixed = summed(scene, group, quantum, period, skipped, shift);
        // 乱数の場面は 64 標本だけ書いてある。
        let last = if scene.samples.len() == 64 { 64 } else { mixed.len() };
        // 周波数を変換する声は、変換の一標本の遅れと、標本の間を直線で補う分だけ違う。
        let same = group.iter().all(|piece| f64::from(piece.format.rate) * f64::from(piece.speed.ratio()) == rate);
        let slack = if same { 1e-6 } else { 0.02 };
        for (index, got) in mixed.iter().enumerate().take(last).skip(if same { 0 } else { 2 }) {
            let want = measured(scene, index);
            for side in 0..2 {
                if (want[side] - got[side]).abs() > slack * want[side].abs().max(1.0) {
                    return Err(format!("{} の {index} 番目の {side}: Windows {} sake {}", scene.name, want[side], got[side]));
                }
            }
        }
        Ok(())
    }

    /// 場面の拍ごとの音を、二拍目の初めから並べて足したもの。
    fn summed(scene: &Scene, group: &[Piece], quantum: usize, period: u32, skipped: u64, shift: isize) -> Vec<[f32; 2]> {
        let first = group[0].at;
        let number = |value: usize| f64::from(u32::try_from(value).expect("場面の中の番号"));
        let rate = number(quantum) * (3e9 / f64::from(period));
        // 場面の初めの拍は何も鳴らさず、書いた標本は次の拍 (鳴らし始める拍) から。
        let mut mixed = vec![[0.0f32; 2]; scene.frames.saturating_sub(quantum)];
        for piece in group {
            let since = piece.at.saturating_sub(first).saturating_mul(3).saturating_add(u64::from(period / 2));
            let pass = match since.checked_div(u64::from(period)).expect("拍は 0 でない") {
                pass if pass < 2 => pass,
                pass if pass < skipped.saturating_add(2) => continue,
                pass => pass.saturating_sub(skipped),
            };
            let Some(pass) = usize::clamped(pass).checked_add_signed(shift).filter(|pass| *pass < PASSES.saturating_sub(1)) else {
                continue;
            };
            let step = rate / (f64::from(piece.format.rate) * f64::from(piece.speed.ratio()));
            let edge = |index: usize| (number(index) * step).round();
            // 流れの一標本が続く間の、出力の標本へ足す。
            let mut index = 0;
            for (offset, slot) in mixed.iter_mut().skip(pass.saturating_mul(quantum)).take(quantum).enumerate() {
                while index < piece.samples.len() && number(offset) >= edge(index.saturating_add(1)) {
                    index = index.saturating_add(1);
                }
                if let Some(sample) = piece.samples.get(index) {
                    slot[0] += sample[0];
                    slot[1] += sample[1];
                }
            }
        }
        mixed
    }

    /// フィルタを通した場面の音は、書いた標本の全てがビットまで一致する。
    fn assert_exact(groups: &[Vec<Piece>], scenes: &[Scene]) {
        assert_eq!(groups.len(), scenes.len());
        for (scene, group) in scenes.iter().zip(groups) {
            let quantum = scene.frames / PASSES;
            let mut first_wrong = None;
            let matched = SHIFTS.clone().any(|shift| {
                let mixed = summed(scene, group, quantum, 30_000_000, 0, shift);
                let wrong = scene.samples.iter().find(|(at, want)| mixed.get(*at).is_some_and(|got| got.map(f32::to_bits) != want.map(f32::to_bits)));
                wrong.map(|(at, want)| first_wrong.get_or_insert_with(|| format!("{} の {at} 番目: Windows {want:?} sake {:?}", scene.name, mixed.get(*at)))).is_none()
            });
            assert!(matched, "{first_wrong:?}");
        }
    }

    #[test]
    fn filtered_sound_matches_windows() {
        let mut groups = played(XAUDIOFILTER, XAUDIOFILTER_EXIT, XAUDIOFILTER_GOLDEN);
        groups.extend(played(XAUDIOFILTAIL, XAUDIOFILTAIL_EXIT, XAUDIOFILTAIL_GOLDEN));
        assert_exact(&groups, &scenes(XAUDIOFMIX_GOLDEN));
    }

    #[test]
    fn filtered_submix_matches_windows() {
        let mut groups = played(XAUDIOBUS, XAUDIOBUS_EXIT, XAUDIOBUS_GOLDEN);
        groups.extend(played(XAUDIOBUSTAIL, XAUDIOBUSTAIL_EXIT, XAUDIOBUSTAIL_GOLDEN));
        assert_exact(&groups, &scenes(XAUDIOSUB_GOLDEN));
    }

    #[test]
    fn adpcm_sound_matches_windows() {
        let mut groups = played(XAUDIOADPLAY, XAUDIOADPLAY_EXIT, XAUDIOADPLAY_GOLDEN);
        let mut scenes = scenes(XAUDIOADPCM_GOLDEN);
        // 最後の 24000 Hz の場面は周波数の変換をホストがするので、値でなく渡る標本の数を比べる: ブロック 512 標本のうち初めの拍の分
        // だけが渡り、残りは出ない。Windows も出力の 480 標本の後は無音。
        let (half, measured) = (groups.pop().expect("場面"), scenes.pop().expect("場面"));
        assert_eq!(half.iter().map(|piece| (piece.format.rate, piece.samples.len())).collect::<Vec<_>>(), [(24_000, 241)]);
        assert!(measured.samples.iter().all(|(at, sample)| *at < 482 || *sample == [0.0, 0.0]));
        assert!(measured.samples.iter().any(|(at, sample)| *at > 470 && *sample != [0.0, 0.0]));
        assert_exact(&groups, &scenes);
    }
}
