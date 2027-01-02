//! 場面の台本の駆動 (`sake_drive::scenes`): 記録と同じ画面が動かずに見えたら着いたとし、着いた画面のウィンドウの
//! 位置へ操作を入れ、期限を過ぎれば止まる。升の色と台本の形は記録する側 (crates/sake-trials) と同じ
//! (tests/scenes/program.txt を両方が読む・書く)。

#[cfg(test)]
mod scenes {
    use kome::Instant;
    use proptest::prelude::*;
    use sake_host::{Border, Button, Frame, InputEvent, Scan, Shown, Vk};
    use sake_drive::scenes::{Scenes, Stand};

    fn at(ms: u64) -> Instant {
        Instant::from_nanos(ms.saturating_mul(1_000_000))
    }

    /// 一色の画面。
    fn plain(window: u32, (left, top): (i32, i32), color: u8, ms: u64) -> Frame {
        Frame { window, left, top, width: 64, height: 48, at: at(ms), shown: Shown::Pixels(vec![color; 64 * 48 * 4]), shape: None, alpha: 255 }
    }

    fn arrive(name: &str, color: u8, still: u64, within: u64) -> String {
        format!("{name} 64x48 {still} {within} {}", format!("{color:02x}").repeat(2304))
    }

    fn click(x: i32, y: i32) -> [Option<InputEvent>; 3] {
        [Some(InputEvent::Move { x, y }), Some(InputEvent::Button { button: Button::Left, down: true }), None]
    }

    fn take3(scenes: &mut Scenes, ms: u64) -> [Option<InputEvent>; 3] {
        [scenes.input(at(ms)), scenes.input(at(ms)), scenes.input(at(ms))]
    }

    const UP: Option<InputEvent> = Some(InputEvent::Button { button: Button::Left, down: false });

    #[test]
    fn a_program_plays_to_its_end() {
        let program = format!("same 24 30 13824\nwait 10\nuntil {} 100 click 1 2\ndo key 13 28\narrive {}\n", arrive("title", 9, 20, 500), arrive("story", 200, 20, 500));
        let mut scenes = Scenes::read(&program).unwrap();
        assert_eq!((scenes.next_input(), scenes.input(at(0)), scenes.next_input()), (Some(at(0)), None, Some(at(10))));
        // 着く前の操作は画面の左上から、間隔ごとに繰り返す。
        assert_eq!(take3(&mut scenes, 10), click(1, 2));
        assert_eq!((scenes.next_input(), scenes.input(at(90)), scenes.next_input()), (Some(at(90)), UP, Some(at(110))));
        assert_eq!(take3(&mut scenes, 110), click(1, 2));
        assert_eq!(scenes.input(at(190)), UP);
        // 記録と同じ画面が見えている間は操作を入れず、動かない間が過ぎたら着く。
        scenes.frame(plain(5, (100, 50), 9, 200));
        assert_eq!((scenes.next_input(), scenes.input(at(219)), scenes.arrivals().len()), (Some(at(220)), None, 0));
        let key = |down| Some(InputEvent::Key { vk: Vk(13), scan: Scan { code: 28, extended: false }, down });
        assert_eq!([scenes.input(at(220)), scenes.input(at(220)), scenes.input(at(300))], [key(true), None, key(false)]);
        assert_eq!(scenes.arrivals().iter().map(|arrival| (arrival.name.as_str(), arrival.at)).collect::<Vec<_>>(), [("title", at(220))]);
        assert!(matches!(scenes.stand(), Stand::Waiting(about) if about.starts_with("arrive story 違う升 768 ")));
        scenes.frame(plain(5, (100, 50), 200, 400));
        assert_eq!((scenes.input(at(420)), scenes.next_input(), scenes.ended(), scenes.stand()), (None, None, true, Stand::Done));
        assert_eq!(scenes.arrivals().len(), 2);
    }

    #[test]
    fn clicks_count_from_the_window_that_arrived() {
        let program = format!("same 0 0 0\narrive {}\ndo click 7 8\nwait 50\n", arrive("title", 9, 5, 500));
        let mut scenes = Scenes::read(&program).unwrap();
        assert_eq!(scenes.input(at(0)), None);
        scenes.frame(plain(5, (100, -50), 9, 1));
        assert_eq!(take3(&mut scenes, 6), click(107, -42));
        assert_eq!((scenes.input(at(86)), scenes.stand(), scenes.ended()), (UP, Stand::Waiting("wait".to_owned()), false));
        assert_eq!((scenes.input(at(136)), scenes.ended()), (None, true));
        assert_eq!(scenes.stand(), Stand::Done);
    }

    /// 色 9 の画面が `still` ミリ秒動かないのを待つ台本を始め、`frames` (ウィンドウ、色、時刻) の画面を見せた駆動。
    fn watching(still: u64, frames: &[(u32, u8, u64)]) -> Scenes {
        let mut scenes = Scenes::read(&format!("same 0 0 0\narrive {}\n", arrive("title", 9, still, 5000))).unwrap();
        assert_eq!(scenes.input(at(0)), None);
        for &(window, color, ms) in frames {
            scenes.frame(plain(window, (0, 0), color, ms));
        }
        scenes
    }

    #[test]
    fn a_screen_that_does_not_hold_still_is_not_an_arrival() {
        // 同じ画面の描き直しと、他のウィンドウの画面では数え直さない。
        let mut scenes = watching(200, &[(5, 9, 100), (5, 9, 200), (6, 1, 210)]);
        assert_eq!((scenes.next_input(), scenes.input(at(300)), scenes.ended()), (Some(at(300)), None, true));
        // 違う画面で数え直す。
        let mut scenes = watching(200, &[(5, 9, 100), (5, 10, 250)]);
        assert_eq!((scenes.input(at(300)), scenes.next_input()), (None, Some(at(5000))));
        scenes.frame(plain(5, (0, 0), 9, 400));
        assert_eq!((scenes.input(at(599)), scenes.ended()), (None, false));
        assert_eq!((scenes.input(at(600)), scenes.ended()), (None, true));
    }

    /// 記録する側と同じ間隔でしか比べない: 間に見せて消えた画面は見ず、最後に見せた画面を次の時刻に比べ、それまで着いたと決めない。
    #[test]
    fn screens_between_looks_are_not_painted() {
        let mut scenes = watching(150, &[(5, 1, 10), (5, 9, 30)]);
        assert_eq!((scenes.next_input(), scenes.input(at(110)), scenes.next_input()), (Some(at(110)), None, Some(at(180))));
        scenes.frame(plain(5, (0, 0), 1, 115));
        scenes.frame(plain(5, (0, 0), 9, 120));
        assert_eq!((scenes.next_input(), scenes.input(at(180)), scenes.ended()), (Some(at(210)), None, false));
        assert_eq!((scenes.input(at(210)), scenes.ended()), (None, true));
        // 比べた時に違う画面なら忘れる。
        let mut scenes = watching(150, &[(5, 9, 100), (5, 1, 110)]);
        assert_eq!((scenes.input(at(250)), scenes.next_input()), (None, Some(at(5000))));
    }

    #[test]
    fn a_screen_already_shown_counts() {
        let mut scenes = Scenes::read(&format!("same 0 0 0\nwait 100\narrive {}\n", arrive("title", 9, 20, 500))).unwrap();
        assert_eq!(scenes.input(at(0)), None);
        scenes.frame(plain(5, (0, 0), 9, 10));
        assert_eq!((scenes.input(at(100)), scenes.next_input()), (None, Some(at(120))));
        assert_eq!((scenes.input(at(120)), scenes.stand()), (None, Stand::Done));
    }

    #[test]
    fn a_late_screen_stops_the_run() {
        let mut scenes = Scenes::read(&format!("same 0 0 0\nuntil {} 30 key 13 28\n", arrive("title", 9, 20, 50))).unwrap();
        while let Some(next) = scenes.next_input() {
            let _ = scenes.input(next);
        }
        assert!(scenes.ended() && scenes.last().is_none());
        assert_eq!(scenes.stand(), Stand::Late("arrive title 画面が出ていない".to_owned()));
        scenes.frame(Frame { width: 32, shown: Shown::Pixels(vec![0; 32 * 48 * 4]), ..plain(1, (0, 0), 0, 60) });
        assert_eq!(scenes.stand(), Stand::Late("arrive title 大きさが違う 32x48".to_owned()));
        assert!(scenes.arrivals().is_empty() && scenes.last().is_some());
    }

    #[test]
    fn a_screen_is_the_same_within_the_limits() {
        // 記録より違う升を 2 つ (差 11 と 10)、全ての差の和を 3 色 x (11 + 10) = 63 にする。
        let mut pixels = vec![9; 64 * 48 * 4];
        for (pixel, value) in [(0, 20), (1, 20), (64, 20), (65, 20), (2, 19), (3, 19), (66, 19), (67, 19)] {
            for byte in pixels.iter_mut().skip(pixel * 4).take(4) {
                *byte = value;
            }
        }
        let frame = Frame { shown: Shown::Pixels(pixels), ..plain(1, (0, 0), 9, 0) };
        for (same, arrived) in [("10 1 63", true), ("10 0 63", false), ("9 1 63", false), ("9 2 63", true), ("10 1 62", false), ("11 0 63", true)] {
            let mut scenes = Scenes::read(&format!("same {same}\narrive {}\n", arrive("title", 9, 5, 500))).unwrap();
            let _ = scenes.input(at(0));
            scenes.frame(frame.clone());
            let _ = scenes.input(at(5));
            assert_eq!(scenes.ended(), arrived, "{same}");
        }
    }

    #[test]
    fn the_part_outside_the_desktop_is_not_compared() {
        // 64x48 のウィンドウの左の 32 画素と上の 24 画素に絵が無い。画面の外にある間だけ記録と同じとみなす。
        let pixels = (0..48).flat_map(|y| (0..64).flat_map(move |x| [if x < 32 || y < 24 { 0 } else { 9 }; 4])).collect();
        let lost = Frame { shown: Shown::Pixels(pixels), ..plain(1, (0, 0), 9, 0) };
        for (desktop, (left, top), arrived) in [
            ("desktop 200x100\n", (-32, -24), true),
            ("desktop 200x100\n", (-32, -22), false),
            ("desktop 200x100\n", (-30, -24), false),
            ("desktop 200x100\n", (0, 0), false),
            ("desktop 200x100\n", (-64, 0), false),
            ("", (-32, -24), false),
        ] {
            let mut scenes = Scenes::read(&format!("same 0 0 0\n{desktop}arrive {}\n", arrive("title", 9, 5, 500))).unwrap();
            let _ = scenes.input(at(0));
            scenes.frame(Frame { left, top, ..lost.clone() });
            let _ = scenes.input(at(5));
            assert_eq!(scenes.ended(), arrived, "{desktop:?} {left},{top}");
        }
    }

    /// 式で決めた画面 (大きさが升で割り切れない)。program.txt は、同じ画面の升の色を書いた台本。
    fn pattern() -> Frame {
        let pixels = (0_u32..50).flat_map(|y| (0_u32..70).flat_map(move |x| [x.saturating_mul(3).saturating_add(y), x.saturating_mul(y), y.saturating_mul(5).saturating_add(7), 0].map(|value| u8::try_from(value % 256).unwrap_or_default()))).collect();
        Frame { width: 70, height: 50, shown: Shown::Pixels(pixels), ..plain(1, (0, 0), 0, 0) }
    }

    #[test]
    fn cells_agree_with_the_recorder() {
        let mut scenes = Scenes::read(include_str!("scenes/program.txt")).unwrap();
        let _ = scenes.input(at(0));
        scenes.frame(pattern());
        let _ = scenes.input(at(2000));
        assert_eq!(scenes.arrivals().first().map(|arrival| arrival.name.as_str()), Some("title"), "{:?}", scenes.stand());
        // 升に分けられない画面は着いた画面にならない。
        let mut scenes = Scenes::read(include_str!("scenes/program.txt")).unwrap();
        let _ = scenes.input(at(0));
        scenes.frame(Frame { shown: Shown::Pixels(Vec::new()), ..pattern() });
        assert_eq!(scenes.stand(), Stand::Waiting("arrive title 大きさが違う 70x50".to_owned()));
    }

    #[test]
    fn a_program_that_is_not_one_is_refused() {
        let short = "title 64x48 1 2 0909".to_owned();
        let not_hex = arrive("title", 9, 1, 2).replace("0909", "zz09");
        let good = arrive("title", 9, 1, 2);
        for (line, why) in [
            ("walk 3".to_owned(), "知らない手: walk"),
            ("wait".to_owned(), "語が足りない"),
            ("wait x".to_owned(), "読めない値: x"),
            ("wait 3 4".to_owned(), "余分な語: 4"),
            ("do push 1 2".to_owned(), "操作でない: push"),
            ("do key 300 1".to_owned(), "読めない値: 300"),
            (format!("arrive {short}"), "升の色の数が違う: 2"),
            (format!("arrive {not_hex}"), "16 進でない"),
            (format!("arrive {}", good.replace("64x48", "64")), "大きさでない"),
            (format!("until {good}"), "語が足りない"),
            (format!("until {good} 0 click 1 2"), "読めない値: 0"),
        ] {
            let refused = Scenes::read(&format!("wait 1\n{line}\n")).unwrap_err();
            assert!(refused.starts_with("2 行: ") && refused.contains(why), "{line:.40}: {refused}");
        }
    }

    proptest! {
        /// 次に動く時刻へ進め続ければ、どんな画面が見えても必ず終わり、押したものは全て離す。
        #[test]
        fn any_run_ends_with_every_press_released(shown in proptest::collection::vec((0u64..300, 0u8..3), 0..12), every in 1u64..60) {
            let mut scenes = Scenes::read(&format!("same 0 0 0\nuntil {} {every} click 1 1\ndo click 2 2\nwait 90\n", arrive("title", 1, 20, 200))).unwrap();
            let mut shown = shown;
            shown.sort_unstable();
            let mut frames = shown.into_iter().peekable();
            let (mut now, mut downs, mut ups) = (0_u64, 0_u32, 0_u32);
            for _ in 0..1000 {
                while let Some(event) = scenes.input(at(now)) {
                    if let InputEvent::Button { down, .. } = event {
                        let count = if down { &mut downs } else { &mut ups };
                        *count = count.saturating_add(1);
                    }
                }
                let Some(next) = scenes.next_input() else { break };
                let next = next.nanos() / 1_000_000;
                prop_assert!(next > now);
                match frames.next_if(|(ms, _)| *ms <= next) {
                    Some((ms, color)) => {
                        now = now.max(ms);
                        scenes.frame(plain(1, (0, 0), color, now));
                        prop_assert_eq!(scenes.last(), Some(&plain(1, (0, 0), color, now)));
                    }
                    None => now = next,
                }
            }
            prop_assert!(scenes.ended() && scenes.next_input().is_none());
            // 着けば終わりまで進み、着かなければ期限で止まる。報告は同じことを文で言う。
            let report = scenes.report(None, 3);
            match scenes.stand() {
                Stand::Done => prop_assert_eq!(report, format!("arrive title {}\ndone\nexited\n", scenes.arrivals()[0].at.nanos() / 1_000_000)),
                Stand::Late(about) => {
                    prop_assert!(scenes.arrivals().is_empty());
                    prop_assert_eq!(report, format!("late {about}\nexited\n"));
                }
                Stand::Waiting(about) => prop_assert!(false, "終わったのに待っている: {about}"),
            }
            prop_assert_eq!(downs, ups);
        }

        /// 枠を見せたウィンドウの画面だけが、枠の中に置いた全体になる。最後に見せたのが他のウィンドウなら無い。
        #[test]
        fn the_whole_window_needs_its_border(framed in 1u32..3, last in 1u32..3) {
            let mut scenes = Scenes::default();
            prop_assert_eq!(scenes.last_window(), None);
            let border = Border { window: framed, left: -1, top: -1, width: 66, height: 50, at: at(1), shown: Shown::Pixels(vec![255; 66 * 50 * 4]) };
            scenes.border(border.clone());
            prop_assert_eq!(scenes.last_window(), None);
            scenes.frame(plain(last, (0, 0), 7, 2));
            prop_assert_eq!(scenes.last_window(), (framed == last).then(|| border.around(&plain(last, (0, 0), 7, 2))));
        }
    }
}
