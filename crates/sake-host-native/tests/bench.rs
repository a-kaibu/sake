//! ベンチの台本の駆動 (`host::bench::Driver`): `BENCH-WAIT` の行から、masu のベンチと同じ時刻と位置の
//! クリックを作る。行はどこで区切って届いても同じクリックになり、ネイティブのホストは標準出力の行に
//! 答えて入力を返し、`sake run --bench` はクリックを待つゲストを (640, 600) のクリックで進める。

#[cfg(test)]
mod bench {
    use kome::Instant;
    use proptest::prelude::*;
    use sake::host::bench::Driver;
    use sake_host_native::{NativeHost, millis};
    use sake::host::{Button, Clock, Console, Control, Frame, Input, InputEvent, Screen, Shown, Stream, Written};

    fn frame(left: i32, top: i32) -> Frame {
        Frame { window: 1, left, top, width: 1280, height: 720, at: Instant::from_nanos(0), shown: Shown::Pixels(Vec::new()) }
    }

    fn at(ms: u64) -> Instant {
        Instant::from_nanos(ms.saturating_mul(1_000_000))
    }

    fn click(x: i32, y: i32, press: u64) -> Vec<(Instant, InputEvent)> {
        vec![
            (at(press), InputEvent::Move { x, y }),
            (at(press), InputEvent::Button { button: Button::Left, down: true }),
            (at(press.saturating_add(50)), InputEvent::Button { button: Button::Left, down: false }),
        ]
    }

    #[test]
    fn a_wait_line_clicks_after_its_delay_at_the_client_point() {
        let mut driver = Driver::default();
        driver.frame(&frame(8, 31));
        driver.write(at(1000), b"BENCH-STATE title 1\r\nBENCH-WAIT 1 click\r\n");
        driver.write(at(2000), b"BENCH-WAIT 2 choice\n");
        driver.write(at(3000), b"BENCH-WAIT 3 idle\n");
        driver.write(at(4000), b"BENCH-WAIT x click\nBENCH-WAITING 4\nBENCH 5\n");
        let mut want = click(648, 631, 1100);
        want.extend(click(648, 461, 2100));
        want.extend(click(648, 631, 6000));
        let got: Vec<_> = driver.pending().iter().cloned().collect();
        assert_eq!(got, want);
        assert_eq!(driver.next_input(), Some(at(1100)));
        assert_eq!(driver.input(at(1099)), None);
        assert_eq!(driver.input(at(1100)), Some(InputEvent::Move { x: 648, y: 631 }));
    }

    proptest! {
        #[test]
        fn any_split_of_the_output_gives_the_same_clicks(cuts in proptest::collection::vec(0usize..200, 0..12), noise in "[ -~]{0,40}") {
            let text = format!("{noise}\nBENCH-WAIT 7 click\r\n{noise}BENCH-WAIT 8\nBENCH-WAIT 9 choice\n");
            let mut whole = Driver::default();
            whole.write(at(10), text.as_bytes());
            let mut cuts: Vec<usize> = cuts.into_iter().map(|cut| cut.min(text.len())).collect();
            cuts.sort_unstable();
            let mut split = Driver::default();
            let mut from = 0;
            for cut in cuts.into_iter().chain([text.len()]) {
                split.write(at(10), &text.as_bytes()[from..cut]);
                from = cut;
            }
            prop_assert_eq!(split.pending(), whole.pending());
            prop_assert!(whole.pending().len() >= 6);
        }
    }

    #[test]
    fn the_bench_driver_clicks_through_a_wait_on_the_native_host() {
        let dir = sake_harness::Scratch::new("bench-host").unwrap();
        let mut plain = NativeHost::new(dir.path().to_path_buf());
        assert_eq!(plain.write(Stream::Out, b"BENCH-WAIT 1 click\n"), Ok(Written::All));
        assert_eq!(plain.next_input(), None);

        let mut host = NativeHost::new(dir.path().to_path_buf()).with_bench();
        host.frame(frame(100, 50));
        assert_eq!(host.write(Stream::Err, b"BENCH-WAIT 1 click\n"), Ok(Written::All));
        assert_eq!(host.next_input(), None);
        assert_eq!(host.write(Stream::Out, b"BENCH-WAIT 1 click\n"), Ok(Written::All));
        let due = host.next_input().unwrap();
        host.sleep_until(due.checked_add(millis(60)).unwrap());
        let now = host.now();
        assert_eq!(host.input(now), Some(InputEvent::Move { x: 740, y: 650 }));
        assert_eq!(host.input(now), Some(InputEvent::Button { button: Button::Left, down: true }));
        assert_eq!(host.input(now), Some(InputEvent::Button { button: Button::Left, down: false }));
        assert_eq!(host.input(now), None);
    }

    #[test]
    fn a_script_delivers_its_inputs_at_their_times() {
        let dir = sake_harness::Scratch::new("script-host").unwrap();
        let script = sake::trace::text::inputs("# 押す\ninput 5000000 move 3 4\n\ninput 5000000 button left down\ninput 9000000 button left up\n").unwrap();
        let mut host = NativeHost::new(dir.path().to_path_buf()).with_virtual_clock().with_script(script);
        let button = |down| Some(InputEvent::Button { button: Button::Left, down });
        // 聞く時刻と、聞く前の次の入力の時刻と、答え。
        for (now, next, event) in [(4, Some(5), None), (5, Some(5), Some(InputEvent::Move { x: 3, y: 4 })), (5, Some(5), button(true)), (5, Some(9), None), (9, Some(9), button(false)), (9, None, None)] {
            assert_eq!((host.next_input(), host.input(at(now))), (next.map(at), event), "{now}");
        }
        assert!(!host.halted());
    }

    #[test]
    fn a_script_refuses_a_line_that_is_not_an_input() {
        for (text, line) in [("input 1 move 1 2\nsleep 3\n", 2), ("input 1 none\n", 1), ("#\ninput x move 1 2\n", 2)] {
            assert!(matches!(sake::trace::text::inputs(text), Err(sake::trace::ReplayError::Format { line: at, .. }) if at == line), "{text}");
        }
    }

    /// 駆動の無い `sake run` では待ち続けるゲストが、`--bench` ではクリックを受けて進み、`BENCH-END` の
    /// 行の後に眠り続けるのを駆動が止めて成功で終わる。
    #[test]
    fn the_command_ends_a_bench_run_at_its_end_line() {
        let mut driver = Driver::default();
        driver.write(at(1), b"BENCH-ENDING\nBENCH-END");
        assert!(!driver.ended());
        driver.write(at(2), b"\r\n");
        assert!(driver.ended());
        let dir = sake_harness::Scratch::new("bench-end").unwrap();
        let mut host = NativeHost::new(dir.path().to_path_buf()).with_bench();
        assert!(!host.halted());
        assert_eq!(host.write(Stream::Out, b"BENCH-END\n"), Ok(Written::All));
        assert!(host.halted());
    }
}
