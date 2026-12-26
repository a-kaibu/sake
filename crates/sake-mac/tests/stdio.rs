//! libSystem の stdio: 溜め方は素直なモデルと比べ、確かめていない形は止まることを見る。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;

#[cfg(test)]
mod stdio {
    use proptest::prelude::*;

    use sake_mac::end::{Case, End, Signal, Unsupported};
    use sake_mac_core::stdio::{BUFFER, Function};
    use sake_testkit::mac::{DYNAMIC_CODE, DYNAMIC_SLOTS, Slot, dynamic};

    use crate::common::hex;
    use crate::runs;

    const NAMES: [&str; 12] = ["_printf", "_write", "_fflush", "___stdoutp", "_exit", "__exit", "_abort", "_puts", "_fputs", "_dup2", "_malloc", "_realloc"];
    const PRINTF: u64 = 0;
    const WRITE: u64 = 1;
    const FFLUSH: u64 = 2;
    const STDOUT: u64 = 3;
    const EXIT: u64 = 4;
    const EXIT_NOW: u64 = 5;
    const ABORT: u64 = 6;
    const PUTS: u64 = 7;
    const FPUTS: u64 = 8;
    const DUP2: u64 = 9;
    const MALLOC: u64 = 10;
    const REALLOC: u64 = 11;

    /// 組み立て中の `main`。呼ぶ所で RSP が 16 の倍数になるように始める。
    struct Main(Vec<u8>);

    impl Main {
        fn new() -> Main {
            // sub rsp, 0x18
            Main(vec![0x48, 0x83, 0xEC, 0x18])
        }

        fn put(&mut self, bytes: &[u8]) {
            self.0.extend_from_slice(bytes);
        }

        fn at_slot(&mut self, before: &[u8], slot: u64) {
            self.put(before);
            let length = u64::try_from(self.0.len().saturating_add(4)).unwrap();
            let distance = u32::try_from(DYNAMIC_SLOTS.saturating_add(slot.saturating_mul(8)).saturating_sub(DYNAMIC_CODE.saturating_add(length))).unwrap();
            self.put(&distance.to_le_bytes());
        }

        fn call(&mut self, slot: u64) {
            self.at_slot(&[0xFF, 0x15], slot);
        }

        /// `register` (ModRM: 0x3D RDI、0x35 RSI) に、飛び越える文字列の番地。
        fn text(&mut self, register: u8, text: &str) {
            let skip = u8::try_from(text.len().saturating_add(1)).unwrap();
            self.put(&[0x48, 0x8D, register, 2, 0, 0, 0, 0xEB, skip]);
            self.put(text.as_bytes());
            self.put(&[0]);
        }

        /// `mov` 32 ビットのレジスタ (命令の番号 `opcode`), `value`。
        fn set(&mut self, opcode: &[u8], value: u32) {
            self.put(opcode);
            self.put(&value.to_le_bytes());
        }

        /// `rdi` か `rsi` (`into` は 0x38・0x30) に `stdout`。
        fn stdout(&mut self, into: u8) {
            self.at_slot(&[0x48, 0x8B, 0x05], STDOUT);
            self.put(&[0x48, 0x8B, into]);
        }

        fn run(mut self) -> (End, Vec<u8>) {
            // xor eax, eax ; add rsp, 0x18 ; ret
            self.put(&[0x31, 0xC0, 0x48, 0x83, 0xC4, 0x18, 0xC3]);
            let slots: Vec<Slot<'_>> = NAMES.iter().map(|name| Slot::Import(name)).collect();
            runs::execute(&dynamic(&self.0, &slots).unwrap(), b"/private/tmp/a", &[b"a"], &[])
        }
    }

    #[derive(Clone, Copy, Debug)]
    enum Step {
        /// `printf("%*d", width, 7)`
        Print(u32),
        /// `write(1, "|", 1)`
        Write,
        Flush,
    }

    #[derive(Clone, Copy, Debug)]
    enum Last {
        Return,
        Exit,
        ExitNow,
        Abort,
    }

    fn built(steps: &[Step], last: Last) -> Main {
        let mut main = Main::new();
        for step in steps {
            match *step {
                Step::Print(width) => {
                    main.text(0x3D, "%*d");
                    main.set(&[0xBE], width);
                    main.set(&[0xBA], 7);
                    main.put(&[0x31, 0xC0]);
                    main.call(PRINTF);
                }
                Step::Write => {
                    main.text(0x35, "|");
                    main.set(&[0xBF], 1);
                    main.set(&[0xBA], 1);
                    main.call(WRITE);
                }
                Step::Flush => {
                    main.stdout(0x38);
                    main.call(FFLUSH);
                }
            }
        }
        match last {
            Last::Return => {}
            Last::Exit => {
                main.put(&[0x31, 0xFF]);
                main.call(EXIT);
            }
            Last::ExitNow => {
                main.put(&[0x31, 0xFF]);
                main.call(EXIT_NOW);
            }
            Last::Abort => main.call(ABORT),
        }
        main
    }

    /// 一バイトずつ考える素直なモデル: 一杯の入れ物にさらに来たら、先に入れ物を書く。
    fn modelled(steps: &[Step], last: Last) -> Vec<u8> {
        let (mut shown, mut held) = (Vec::new(), Vec::new());
        for step in steps {
            match *step {
                Step::Print(width) => {
                    for byte in format!("{:>width$}", 7, width = usize::try_from(width).unwrap()).bytes() {
                        if held.len() == BUFFER {
                            shown.append(&mut held);
                        }
                        held.push(byte);
                    }
                }
                Step::Write => shown.push(b'|'),
                Step::Flush => shown.append(&mut held),
            }
        }
        if !matches!(last, Last::ExitNow) {
            shown.append(&mut held);
        }
        shown
    }

    fn step() -> impl Strategy<Value = Step> {
        let near = u32::try_from(BUFFER).unwrap();
        prop_oneof![
            3 => prop_oneof![0..100_u32, near.saturating_sub(3)..near.saturating_add(3), 0..near.saturating_mul(3)].prop_map(Step::Print),
            2 => Just(Step::Write),
            1 => Just(Step::Flush),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        #[test]
        fn printing_matches_the_model(steps in prop::collection::vec(step(), 0..8), last in prop::sample::select(vec![Last::Return, Last::Exit, Last::ExitNow, Last::Abort])) {
            let (end, out) = built(&steps, last).run();
            let expected = if matches!(last, Last::Abort) { End::Signaled(Signal::Abort) } else { End::Exited(0) };
            prop_assert_eq!(end, expected);
            prop_assert!(out == modelled(&steps, last), "{} bytes", out.len());
        }
    }

    /// 可変長の引数は、レジスタの次にスタックから、小数は XMM から読む (System V)。
    #[test]
    fn the_arguments_come_from_registers_and_the_stack() {
        let mut main = Main::new();
        main.text(0x3D, "%d%d%d%d%d%d%d %.1f");
        // mov qword [rsp], 6 ; mov qword [rsp+8], 7 ; mov rax, 2.5 ; movq xmm0, rax
        main.put(&[0x48, 0xC7, 0x04, 0x24, 6, 0, 0, 0, 0x48, 0xC7, 0x44, 0x24, 0x08, 7, 0, 0, 0, 0x48, 0xB8]);
        main.put(&2.5_f64.to_bits().to_le_bytes());
        main.put(&[0x66, 0x48, 0x0F, 0x6E, 0xC0]);
        // esi, edx, ecx, r8d, r9d ; mov al, 1
        for (opcode, value) in [(&[0xBE][..], 1), (&[0xBA], 2), (&[0xB9], 3), (&[0x41, 0xB8], 4), (&[0x41, 0xB9], 5)] {
            main.set(opcode, value);
        }
        main.put(&[0xB0, 1]);
        main.call(PRINTF);
        let (end, out) = main.run();
        assert_eq!((end, hex(&out)), (End::Exited(0), hex(b"1234567 2.5")));
    }

    /// 確かめていない使い方は、違う出力を書かずに止まる。
    #[test]
    fn what_was_not_measured_stops() {
        let stops = |main: Main, function: Function, case: Case| {
            assert_eq!(main.run(), (End::Unsupported(Unsupported::Use(function.number(), case)), Vec::new()), "{function:?}");
        };
        let mut main = Main::new();
        main.text(0x3D, "%n");
        main.call(PRINTF);
        stops(main, Function::Printf, Case::Format);
        // fputs("a", (FILE *)0)
        let mut main = Main::new();
        main.text(0x3D, "a");
        main.put(&[0x31, 0xF6]);
        main.call(FPUTS);
        stops(main, Function::Fputs, Case::Stream);
        // dup2(2, 1) の後の puts
        let mut main = Main::new();
        main.set(&[0xBF], 2);
        main.set(&[0xBE], 1);
        main.call(DUP2);
        main.text(0x3D, "a");
        main.call(PUTS);
        stops(main, Function::Puts, Case::Buffering);
        // malloc(8 GiB)
        let mut main = Main::new();
        main.put(&[0x48, 0xBF]);
        main.put(&(1_u64 << 33).to_le_bytes());
        main.call(MALLOC);
        stops(main, Function::Malloc, Case::Heap);
        // realloc(塊でない番地, 1)
        let mut main = Main::new();
        main.put(&[0x48, 0x89, 0xE7]);
        main.set(&[0xBE], 1);
        main.call(REALLOC);
        stops(main, Function::Realloc, Case::Heap);
    }
}
