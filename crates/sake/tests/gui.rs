//! 小さな GUI (guest/gui.c と sake::win::user::paint・sake::win::gdi::surface::Region)。
//!
//! - 縦断シナリオ: 音の装置の無い偽のホストで、ゲストの出力が Windows 実機 (`guest/gui.golden`、
//!   音の装置の無い CI) と同じ。ホストへ見せた画面は、ゲストが GetPixel で読んだ色と同じ。
//! - 音の装置のあるホスト: 'S' のキーで鳴らした音が CALLBACK_WINDOW の通知と一緒に届き、ホストの
//!   Speaker が同じ PCM を受ける。出力の違いは音の行だけ。
//! - 記録と再生: 無作為な時刻のホストの入力を受けた GUI の実行を記録し、再生すると同じ実行になる。
//! - 領域の性質試験: 足した矩形の和と重なりが画素の集合の模型と一致し、矩形は互いに重ならない。

#[cfg(test)]
mod gui {
    use std::collections::BTreeSet;

    use kome::Instant;
    use proptest::prelude::*;
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::host::{Button, Frame, InputEvent, Scan, Sound, SoundFormat, Vk};
    use sake::run::{Options, Speakers, run};
    use sake::trace::{self, text};
    use sake::win::gdi::surface::{Area, Region};
    use sake_testkit::{GUI, GUI_EXIT, GUI_GOLDEN};

    fn without_speakers() -> Options {
        Options { speakers: Speakers::None, ..Options::default() }
    }

    /// 画面の (x, y) の COLORREF (0x00BBGGRR)。
    fn color(frame: &Frame, x: u32, y: u32) -> Option<u32> {
        let at = usize::try_from(y.checked_mul(frame.width)?.checked_add(x)?.checked_mul(4)?).ok()?;
        let [blue, green, red, _] = <[u8; 4]>::try_from(frame.pixels.get(at..at.checked_add(4)?)?).ok()?;
        Some(u32::from(blue) << 16 | u32::from(green) << 8 | u32::from(red))
    }

    #[test]
    fn the_gui_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GUI, without_speakers());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GUI_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GUI_GOLDEN));
        assert!(host.stderr().is_empty());
        assert!(host.sounds().is_empty());
    }

    /// ホストへ見せた最後の画面は、ゲストが最後に GetPixel で読んだ色 (guest/gui.golden の
    /// pixels.direct と apart.*) と同じで、クライアントの位置と大きさを持つ。
    #[test]
    fn the_host_sees_what_the_guest_reads() {
        let mut host = FakeHost::new(Behavior::default());
        run(&mut host, GUI, without_speakers());
        let frame = host.frames().last().cloned().unwrap();
        assert_eq!((frame.left, frame.top, frame.width, frame.height), (100, 100, 160, 120));
        let golden = String::from_utf8_lossy(GUI_GOLDEN).into_owned();
        let direct = golden.lines().find(|line| line.starts_with("pixels.direct ")).unwrap();
        let read: Vec<u32> = direct.split(' ').skip(2).map(|value| u32::from_str_radix(value.trim_start_matches("0x"), 16).unwrap()).collect();
        let points = [(0, 0), (31, 21), (40, 30), (47, 37), (48, 38), (4, 4), (120, 90), (80, 100), (159, 119)];
        for ((x, y), expected) in points.into_iter().zip(&read) {
            assert_eq!(color(&frame, x, y), Some(*expected), "({x}, {y})");
        }
        let line = |name: &str| golden.lines().find_map(|line| line.strip_prefix(name)).map(|value| u32::from_str_radix(value.trim_start_matches("0x"), 16).unwrap());
        assert_eq!(color(&frame, 15, 55), line("apart.left="));
        assert_eq!(color(&frame, 35, 55), line("apart.gap="));
        assert_eq!(color(&frame, 55, 55), line("apart.right="));
        // 見せた画面の数は、描いた後の EndPaint と ReleaseDC の数を超えない。
        let releases = golden.lines().filter(|line| line.starts_with("paint.end=") || line.contains("release=")).count();
        assert!(host.frames().len() <= releases);
    }

    /// 音の装置があれば 'S' で鳴らし、通知 (MM_WOM_OPEN・MM_WOM_DONE・MM_WOM_CLOSE) が届く。
    /// 出力の違いは音の行だけで、ホストは書いた PCM を受ける。
    #[test]
    fn with_a_speaker_the_sound_reaches_the_host() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GUI, Options::default());
        assert_eq!(outcome.end, End::Exited { code: GUI_EXIT, exception: None });
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        let golden = String::from_utf8_lossy(GUI_GOLDEN).into_owned();
        let sound = |line: &&str| line.starts_with("sound.") || line.contains("msg=0x000003b");
        let quiet: Vec<&str> = stdout.lines().filter(|line| !sound(line)).collect();
        let expected: Vec<&str> = golden.lines().filter(|line| !sound(line)).collect();
        assert_eq!(quiet, expected);
        let sounds: Vec<&str> = stdout.lines().filter(sound).collect();
        assert_eq!(
            sounds,
            [
                "sound.devices=0x00000001",
                "sound.open=0x00000000",
                "sound.prepare=0x00000000",
                "sound.write=0x00000000",
                "proc depth=0x00000000 msg=0x000003bb wparam=handle lparam=0",
                "proc depth=0x00000000 msg=0x000003bd wparam=handle lparam=header",
                "sound.unprepare=0x00000000",
                "sound.close=0x00000000",
                "proc depth=0x00000000 msg=0x000003bc wparam=handle lparam=0",
            ]
        );
        let square: Vec<u8> = (0..400u32).map(|i| if (i / 10) % 2 != 0 { 0xC0 } else { 0x40 }).collect();
        let played: Vec<u8> = host.sounds().iter().flat_map(|sound| if let Sound::Play { bytes, .. } = sound { bytes.clone() } else { Vec::new() }).collect();
        assert_eq!(played, square);
        assert!(matches!(host.sounds().first(), Some(Sound::Open { format: SoundFormat { rate: 8000, channels: 1, bits: 8 }, .. })));
        assert!(matches!(host.sounds().last(), Some(Sound::Close { .. })));
    }

    fn event() -> impl Strategy<Value = InputEvent> {
        let button = prop_oneof![Just(Button::Left), Just(Button::Right)];
        prop_oneof![
            (100i32..260, 100i32..220).prop_map(|(x, y)| InputEvent::Move { x, y }),
            (button, any::<bool>()).prop_map(|(button, down)| InputEvent::Button { button, down }),
            (prop_oneof![Just(b'G'), Just(b'A'), Just(b'S')], any::<bool>()).prop_map(|(vk, down)| InputEvent::Key { vk: Vk(vk), scan: Scan { code: 0x22, extended: false }, down }),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

        /// 記録したホストの入力を再生すると、同じ実行になる (描画と画面の出力を含む)。
        #[test]
        fn recorded_input_replays_the_same(events in prop::collection::vec((0u64..2_500, event()), 0..16)) {
            let mut host = FakeHost::new(Behavior::default());
            for (millis, event) in events {
                host.add_input(Instant::from_nanos(millis.saturating_mul(1_000_000)), event);
            }
            let (outcome, recorded, _) = trace::record(host, GUI, without_speakers());
            let parsed = text::parse(&text::write(&recorded)).unwrap();
            prop_assert_eq!(&parsed, &recorded);
            let replayed = trace::replay(&parsed, GUI, parsed.header.options().unwrap()).unwrap();
            prop_assert_eq!(replayed.end, outcome.end);
            prop_assert_eq!(replayed.steps, outcome.steps);
        }

        /// 領域: 足した矩形の和は画素の集合の和で、矩形は互いに重ならない。重なりは集合の積。
        #[test]
        fn regions_are_pixel_sets(rects in prop::collection::vec((0i64..12, 0i64..12, 0i64..8, 0i64..8), 0..8), cut in (0i64..12, 0i64..12, 0i64..10, 0i64..10)) {
            let pixels = |area: Area| -> BTreeSet<(i64, i64)> { (area.top..area.bottom).flat_map(|y| (area.left..area.right).map(move |x| (x, y))).collect() };
            let mut region = Region::default();
            let mut model = BTreeSet::new();
            for (x, y, width, height) in rects {
                let area = Area::at(x, y, width, height);
                region.add(area);
                model.extend(pixels(area));
            }
            let mut seen = BTreeSet::new();
            for area in region.areas() {
                prop_assert!(!area.is_empty());
                for pixel in pixels(*area) {
                    prop_assert!(seen.insert(pixel), "重なる矩形 {:?}", area);
                }
            }
            prop_assert_eq!(&seen, &model);
            let (x, y, width, height) = cut;
            let cut = Area::at(x, y, width, height);
            let cut_pixels = pixels(cut);
            let inside: BTreeSet<(i64, i64)> = region.intersect(cut).areas().iter().flat_map(|area| pixels(*area)).collect();
            prop_assert_eq!(inside, model.intersection(&cut_pixels).copied().collect::<BTreeSet<_>>());
            let bounds = region.bounds();
            prop_assert_eq!(bounds.is_none(), model.is_empty());
            for (px, py) in &model {
                prop_assert!(region.contains(*px, *py));
                prop_assert!(bounds.is_some_and(|bounds| bounds.contains(*px, *py)));
            }
        }
    }
}
