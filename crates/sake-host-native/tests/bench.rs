//! ベンチの台本の駆動 (`host::bench::Driver`): `BENCH-WAIT` の行から、masu のベンチと同じ時刻と位置の
//! クリックを作る (駆動そのものは sake-drive の試験)。ネイティブのホストは標準出力の行に
//! 答えて入力を返し、`sake run --bench` はクリックを待つゲストを (640, 600) のクリックで進める。

#[cfg(test)]
mod bench {
    use kome::Instant;
    use sake_host_native::{NativeHost, millis};
    use sake::host::{Button, Clock, Console, Control, Frame, Input, InputEvent, Screen, Shown, Stream, Written};

    fn at(ms: u64) -> Instant {
        Instant::from_nanos(ms.saturating_mul(1_000_000))
    }

    #[test]
    fn the_bench_driver_clicks_through_a_wait_on_the_native_host() {
        let dir = sake_harness::Scratch::new("bench-host").unwrap();
        let mut plain = NativeHost::new(dir.path().to_path_buf());
        assert_eq!(plain.write(Stream::Out, b"BENCH-WAIT 1 click\n"), Ok(Written::All));
        assert_eq!(plain.next_input(), None);

        let mut host = NativeHost::new(dir.path().to_path_buf()).with_bench();
        host.frame(Frame { window: 1, left: 100, top: 50, width: 1280, height: 720, at: at(0), shown: Shown::Pixels(Vec::new()), shape: None, alpha: 255 });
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
        let script = sake_trace::text::inputs("# 押す\ninput 5000000 move 3 4\n\ninput 5000000 button left down\ninput 9000000 button left up\n").unwrap();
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
            assert!(matches!(sake_trace::text::inputs(text), Err(sake_trace::ReplayError::Format { line: at, .. }) if at == line), "{text}");
        }
    }

    /// 駆動の無い `sake run` では待ち続けるゲストが、`--bench` ではクリックを受けて進み、`BENCH-END` の
    /// 行の後に眠り続けるのを駆動が止めて成功で終わる。
    #[test]
    fn the_command_ends_a_bench_run_at_its_end_line() {
        let dir = sake_harness::Scratch::new("bench-end").unwrap();
        let mut host = NativeHost::new(dir.path().to_path_buf()).with_bench();
        assert!(!host.halted());
        assert_eq!(host.write(Stream::Out, b"BENCH-END\n"), Ok(Written::All));
        assert!(host.halted());
    }
}
