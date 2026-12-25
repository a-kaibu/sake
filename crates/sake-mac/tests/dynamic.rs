//! 動的リンクのコマンドを、自前の libSystem で最後まで動かす。

#[cfg(test)]
mod common;

#[cfg(test)]
mod dynamic {
    use sake_host_fake::{Behavior, FakeHost};
    use sake_mac::end::{End, Linkage, Name, Signal, Unsupported};
    use sake_mac::input::Whole;
    use sake_mac::run::{Options, run};
    use sake_mac::stack::Contents;
    use sake_testkit::mac::{DYNAMIC_CODE, DYNAMIC_SLOTS, Slot, dynamic};
    use sake_core::exec::Reference;

    use crate::common::{files, hex};

    /// 組み立て中の `main`。`rip` からの距離は、置く位置から数える。
    #[derive(Default)]
    struct Main(Vec<u8>);

    impl Main {
        fn put(&mut self, bytes: &[u8]) {
            self.0.extend_from_slice(bytes);
        }

        /// 欄 `slot` を指す命令: `before` の後に距離を置き、`after` が続く。
        fn at_slot(&mut self, before: &[u8], slot: u64, after: &[u8]) {
            self.put(before);
            let length = u64::try_from(self.0.len().saturating_add(4).saturating_add(after.len())).unwrap();
            let target = DYNAMIC_SLOTS.saturating_add(slot.saturating_mul(8));
            let distance = u32::try_from(target.saturating_sub(DYNAMIC_CODE.saturating_add(length))).unwrap();
            self.put(&distance.to_le_bytes());
            self.put(after);
        }

        /// `call [rip+欄]`。
        fn call(&mut self, slot: u64) {
            self.at_slot(&[0xFF, 0x15], slot, &[]);
        }
    }

    fn execute(file: &[u8], arguments: &[&[u8]]) -> (End, Vec<u8>) {
        let mut host = FakeHost::new(Behavior::default());
        let contents = Contents { path: b"/private/tmp/a", arguments, environment: &[] };
        let outcome = run(&mut host, &mut Whole(&[]), &mut Reference, &mut files(), file, contents, Options { step_limit: 10_000, ..Options::default() });
        (outcome.end, host.stdout().to_vec())
    }

    /// `write` を呼び、引数を読み、戻り値で終わる。RSP は呼ぶ所で 16 の倍数、ファイルの中を指す番地はずらした分が足される。
    #[test]
    fn a_dynamic_command_calls_libsystem() {
        let mut main = Main::default();
        // mov r12, rdi ; mov r14, rsi ; sub rsp, 8 ; mov rax, rsp ; and al, 15 ; movzx r13d, al
        main.put(&[0x49, 0x89, 0xFC, 0x49, 0x89, 0xF6, 0x48, 0x83, 0xEC, 0x08, 0x48, 0x89, 0xE0, 0x24, 0x0F, 0x44, 0x0F, 0xB6, 0xE8]);
        // write(1, 欄 1 の指す所, 3)
        main.put(&[0xBF, 1, 0, 0, 0]);
        main.at_slot(&[0x48, 0x8B, 0x35], 1, &[]);
        main.put(&[0xBA, 3, 0, 0, 0]);
        main.call(0);
        // write(1, argv[1], 3)
        main.put(&[0xBF, 1, 0, 0, 0, 0x49, 0x8B, 0x76, 0x08, 0xBA, 3, 0, 0, 0]);
        main.call(0);
        // add rsp, 8 ; mov eax, r12d ; add eax, r13d ; ret
        main.put(&[0x48, 0x83, 0xC4, 0x08, 0x44, 0x89, 0xE0, 0x44, 0x01, 0xE8, 0xC3]);
        let text = DYNAMIC_CODE.saturating_add(u64::try_from(main.0.len()).unwrap());
        main.put(b"hi\n");
        let file = dynamic(&main.0, &[Slot::Import("_write"), Slot::Own(text)]).unwrap();
        let (end, out) = execute(&file, &[b"a", b"xyz"]);
        assert_eq!((end, hex(&out)), (End::Exited(2), hex(b"hi\nxyz")));
    }

    /// 失敗は -1 を返し、`___error` の指す所に errno を書く。
    #[test]
    fn a_failing_call_sets_errno() {
        let mut main = Main::default();
        // sub rsp, 8 ; write(99, 0, 0) ; mov r12, rax
        main.put(&[0x48, 0x83, 0xEC, 0x08, 0xBF, 99, 0, 0, 0, 0x31, 0xF6, 0x31, 0xD2]);
        main.call(0);
        main.put(&[0x49, 0x89, 0xC4]);
        main.call(1);
        // mov eax, [rax] ; add rsp, 8 ; inc r12 ; add eax, r12d ; ret
        main.put(&[0x8B, 0x00, 0x48, 0x83, 0xC4, 0x08, 0x49, 0xFF, 0xC4, 0x44, 0x01, 0xE0, 0xC3]);
        let file = dynamic(&main.0, &[Slot::Import("_write"), Slot::Import("___error")]).unwrap();
        assert_eq!(execute(&file, &[b"a"]), (End::Exited(9), Vec::new()));
    }

    /// `_exit` は戻らない。番地を書いた後の欄には書けない。
    #[test]
    fn slots_are_read_only_after_linking() {
        let mut main = Main::default();
        main.put(&[0xBF, 7, 0, 0, 0]);
        main.call(0);
        let exits = dynamic(&main.0, &[Slot::Import("_exit")]).unwrap();
        assert_eq!(execute(&exits, &[b"a"]).0, End::Exited(7));
        let mut main = Main::default();
        // mov byte [rip+欄 0], 0
        main.at_slot(&[0xC6, 0x05], 0, &[0]);
        main.put(&[0xC3]);
        let writes = dynamic(&main.0, &[Slot::Import("_exit")]).unwrap();
        assert_eq!(execute(&writes, &[b"a"]).0, End::Signaled(Signal::Bus));
    }

    /// 無い名前は、始める前に名前を添えて止まる。
    #[test]
    fn a_missing_name_is_reported() {
        let file = dynamic(&[0xC3], &[Slot::Import("_write"), Slot::Import("_printf")]).unwrap();
        let end = execute(&file, &[b"a"]).0;
        assert_eq!(end, End::Unsupported(Unsupported::Linking(Linkage::Symbol(Name::new(b"_printf")))));
        assert_eq!(format!("{end:?}"), "Unsupported(Linking(Symbol(\"_printf\")))");
    }

    /// 番人の値は 0 でなく、`__stack_chk_fail` と `abort` は SIGABRT で終わる。
    #[test]
    fn the_guard_is_set_and_abort_ends_the_process() {
        let mut main = Main::default();
        // mov rax, [rip+欄 0] ; cmp qword [rax], 0 ; je (ret へ) ; call [rip+欄 1] ; ret
        main.at_slot(&[0x48, 0x8B, 0x05], 0, &[]);
        main.put(&[0x48, 0x83, 0x38, 0x00, 0x74, 0x06]);
        main.call(1);
        main.put(&[0xC3]);
        let names = [b"___stack_chk_fail".as_slice(), b"_abort"];
        for name in names {
            let name = std::str::from_utf8(name).unwrap();
            let file = dynamic(&main.0, &[Slot::Import("___stack_chk_guard"), Slot::Import(name)]).unwrap();
            assert_eq!(execute(&file, &[b"a"]).0, End::Signaled(Signal::Abort), "{name}");
        }
    }

    /// 本物の macOS 26 が答えた実行ファイル (kikizake の組 dynamic) は、出力も終わり方も同じ。記録のときと同じ道で動かす。
    #[test]
    fn every_dynamic_file_ends_as_on_macos() {
        let recorded = sake_testkit::mac::dynamic_files().unwrap();
        assert_eq!(recorded.len(), 17);
        for (number, (name, file, expected)) in recorded.into_iter().enumerate() {
            let path = format!("/private/tmp/kikizake-loads/{number}");
            let mut host = FakeHost::new(Behavior::default());
            let arguments: &[&[u8]] = &[path.as_bytes()];
            let contents = Contents { path: path.as_bytes(), arguments, environment: &[] };
            let outcome = run(&mut host, &mut Whole(&[]), &mut Reference, &mut files(), &file, contents, Options { step_limit: 10_000, ..Options::default() });
            let end = match outcome.end {
                End::Exited(code) => format!("exit {code}"),
                End::Signaled(signal) => format!("signal {}", signal.number()),
                end @ (End::Refused(_) | End::ArgumentsTooLong | End::Unsupported(_) | End::Aborted(_) | End::Host(_)) => format!("{end:?}"),
            };
            let line = format!("{end} {}", hex(host.stdout()));
            assert_eq!(line.trim_end(), expected, "{name}");
        }
    }
}
