//! 本物の macOS 26 の答えとの照合。
//!
//! 実行ファイル 488 個 (sake-macho の tests/macos) は、読み込みから終わりまでをこの crate で動かし、出力と終わり方を比べる。
//! ファイルの操作の列 14,509 件 (sake-files の tests/macos) は、番号・旗・errno・ゲストのメモリの受け渡しまで通して比べる。

#[cfg(test)]
mod macos {
    use std::fmt::Write as _;

    use kome::{AddrWidth, Duration, InstanceId, Kernel, Limits, Prot};
    use proptest::prelude::*;
    use sake_cpu::Flags;
    use sake_files::store::InMemory;
    use sake_files::{Access, Files, Identity, Rules, Start};
    use sake_guestmem::region::VecRegion;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_mac::calls::{ERROR, INPUT, OUTPUT, Service};
    use sake_mac::end::{Case, End, Signal, Unsupported};
    use sake::run::WideExecutor;
    use sake_jit::WideJit;
    use sake_mac::run::{self, Options, Outcome, Reference};
    use sake_process::abort::Abort;
    use sake_process::space::Space;
    use sake_mac::stack::{Contents, Stack, Taken, initial};
    use sake_macho::Refusal;
    use sake_ssa::x64::X64;
    use sake_wasm::dispatch::Limits as Blocks;
    use sake_wasm::wide::dispatch::{Profile, WideTranslator};
    use sake_wasmi::wide::Wasmi;
    use sake_x64::exec::Exit;
    use sake_x64::{Cpu, Reg};

    const SUITES: [&str; 5] = [
        include_str!("../../sake-files/tests/macos/open.txt"),
        include_str!("../../sake-files/tests/macos/names.txt"),
        include_str!("../../sake-files/tests/macos/descriptors.txt"),
        include_str!("../../sake-files/tests/macos/rights.txt"),
        include_str!("../../sake-files/tests/macos/programs.txt"),
    ];

    const CONTENTS: Contents<'static> = Contents { path: b"/private/tmp/a", arguments: &[b"/private/tmp/a"], environment: &[] };

    /// 権限 0700 の空のディレクトリに居る普通の利用者。記述子 0・1・2 は端の開いた外の口。
    fn files() -> Files<InMemory> {
        let start = Start { identity: Identity { user: 501, group: 20 }, root: Identity { user: 501, group: 0 }, mode: 0o700, mask: 0o022, descriptors: 64 };
        let mut files = Files::new(Rules::MACOS, start, InMemory::new(1 << 24));
        for (fd, outside, access) in [(0, INPUT, Access::Read), (1, OUTPUT, Access::Write), (2, ERROR, Access::Write)] {
            files.attach(fd, outside, access).unwrap();
        }
        files
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().fold(String::new(), |mut text, byte| {
            write!(text, "{byte:02x}").unwrap();
            text
        })
    }

    type Jit = WideJit<X64, Wasmi<X64>>;

    /// 翻訳したコードで動かす実行器。`cold` 回までは参照実行器で動かしてから翻訳する。
    fn translated(cold: u32) -> Jit {
        WideJit(WideTranslator::new(Wasmi::new().unwrap(), Profile { translate_after: cold, ..Profile::OPTIMIZING }, Blocks::DEFAULT))
    }

    /// `executor` で `steps` 個までの命令を実行した終わり方と出力。
    fn execute_with<X: WideExecutor<Cpu, Exit = Exit>>(executor: &mut X, file: &[u8], steps: u64) -> (Outcome, Vec<u8>) {
        let mut host = FakeHost::new(Behavior::default());
        let options = Options { step_limit: steps, slide: 0x123_4000, ..Options::default() };
        let outcome = run::run(&mut host, executor, &mut files(), file, CONTENTS, options);
        (outcome, host.stdout().to_vec())
    }

    fn execute(file: &[u8]) -> (End, Vec<u8>) {
        let (outcome, out) = execute_with(&mut Reference, file, 100_000);
        (outcome.end, out)
    }

    /// 記録された全ての実行ファイルが、翻訳したコードでも参照実行器と同じ命令の数で同じ終わり方をし、同じ出力を出す。一つの
    /// 実行器を使い回すので、前の実行のコードが残れば違う終わり方になる。
    #[test]
    fn translated_programs_end_as_the_reference() {
        let mut jit = translated(0);
        for (name, file, _) in sake_testkit::mac::files().unwrap() {
            assert_eq!(execute_with(&mut jit, &file, 100_000), execute_with(&mut Reference, &file, 100_000), "{name}");
        }
        assert!(jit.0.stats().translated > 400, "{:?}", jit.0.stats());
    }

    /// 32 KiB のスタックへ頁をまたぐ番地で書き、読んで整数と倍精度で足し合わせるループを二度回す。一度めは誤差の無い計算だけで、
    /// その終わりの割り算が初めて不正確の印を立てる。どちらもほぼ全ての命令が翻訳したコードの中で動き、途中のどこで実行量を使い切っても、
    /// 結果は参照実行器と同じ。
    #[test]
    fn a_loop_of_exact_floats_stays_translated_until_the_first_rounding() {
        const LOOP: [u8; 136] = [
            0x48, 0x81, 0xEC, 0x10, 0x80, 0x00, 0x00, 0x41, 0xBD, 0x02, 0x00, 0x00, 0x00, 0x41, 0xBC, 0x04, 0x00, 0x00, 0x00, 0x31,
            0xC9, 0x8D, 0x04, 0x49, 0x44, 0x01, 0xE0, 0x89, 0x44, 0x8C, 0x01, 0xFF, 0xC1, 0x81, 0xF9, 0x00, 0x20, 0x00, 0x00, 0x75,
            0xEC, 0x31, 0xC9, 0xF3, 0x0F, 0x6F, 0x4C, 0x8C, 0x01, 0x66, 0x0F, 0xFE, 0xC1, 0xF3, 0x0F, 0xE6, 0xD1, 0x66, 0x0F, 0x58,
            0xDA, 0xF2, 0x0F, 0x59, 0xD2, 0xF2, 0x0F, 0x58, 0xDA, 0x83, 0xC1, 0x04, 0x81, 0xF9, 0x00, 0x20, 0x00, 0x00, 0x75, 0xDB,
            0x41, 0xFF, 0xCC, 0x75, 0xBE, 0xB8, 0x03, 0x00, 0x00, 0x00, 0xF2, 0x0F, 0x2A, 0xE8, 0xF2, 0x0F, 0x5E, 0xDD, 0x41, 0xFF,
            0xCD, 0x75, 0xA6, 0xF3, 0x0F, 0x7F, 0x04, 0x24, 0x66, 0x0F, 0x11, 0x5C, 0x24, 0x10, 0xBF, 0x01, 0x00, 0x00, 0x00, 0x48,
            0x89, 0xE6, 0xBA, 0x20, 0x00, 0x00, 0x00, 0xB8, 0x04, 0x00, 0x00, 0x02, 0x0F, 0x05, 0x31, 0xFF,
        ];
        let file = program(&[&LOOP[..], &EXIT].concat(), &[]);
        for limit in [1, 1000, 77_777, 1_000_000] {
            let mut jit = translated(2);
            let (outcome, out) = execute_with(&mut jit, &file, limit);
            assert_eq!((outcome, out.clone()), execute_with(&mut Reference, &file, limit), "{limit}");
            if limit == 1_000_000 {
                assert_eq!((outcome.end, out.len()), (End::Exited(0), 32));
                let stats = jit.0.stats();
                assert!(stats.interpreted < outcome.steps / 100, "{stats:?}");
            }
        }
    }

    #[test]
    fn every_file_ends_as_on_macos() {
        let (mut wrong, mut outside) = (Vec::new(), Vec::new());
        let files = sake_testkit::mac::files().unwrap();
        assert_eq!(files.len(), 488);
        for (name, file, expected) in files {
            let (end, out) = execute(&file);
            let end = match end {
                End::Exited(code) => format!("exit {code}"),
                End::Signaled(signal) => format!("signal {}", signal.number()),
                End::Refused(Refusal::NotExecutable) => "errno 8".to_owned(),
                End::Refused(Refusal::OtherProcessor) => "errno 86".to_owned(),
                End::Refused(Refusal::BadTable) => "errno 88".to_owned(),
                // 動的リンカから始まる三つと、IRETQ (0xCF) から始まる一つは、対応範囲の外だと答えて止まる。
                End::Unsupported(_) => {
                    outside.push((name, format!("{end:?}")));
                    continue;
                }
                End::Refused(Refusal::Killed(_)) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_) => format!("{end:x?}"),
            };
            let answer = format!("{end} {}", hex(&out));
            if answer.trim_end() != expected {
                wrong.push(format!("{name}: {answer} (macOS は {expected})"));
            }
        }
        let ends: Vec<_> = outside.iter().map(|(name, end)| (*name, end.split_once(" {").map_or(end.as_str(), |(kind, _)| kind))).collect();
        assert_eq!(ends, [
            ("start-at-header", "Unsupported(Instruction(Unsupported"),
            ("with-linker", "Unsupported(Linker)"),
            ("with-linker-flags-4", "Unsupported(Linker)"),
            ("with-linker-flags-85", "Unsupported(Linker)"),
        ]);
        assert!(wrong.is_empty(), "{} 件: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
    }

    /// 操作の名前・番号・引数の種類 (i 数、s 名前、b 書くバイト列、o 読む場所)。
    const CALLS: [(&str, u32, &str); 25] = [
        ("read", 3, "io"),
        ("write", 4, "ib"),
        ("open", 5, "sii"),
        ("close", 6, "i"),
        ("link", 9, "ss"),
        ("unlink", 10, "s"),
        ("chdir", 12, "s"),
        ("chmod", 15, "si"),
        ("access", 33, "si"),
        ("dup", 41, "i"),
        ("pipe", 42, ""),
        ("symlink", 57, "ss"),
        ("readlink", 58, "so"),
        ("umask", 60, "i"),
        ("dup2", 90, "ii"),
        ("fcntl", 92, "iii"),
        ("rename", 128, "ss"),
        ("mkdir", 136, "si"),
        ("rmdir", 137, "s"),
        ("pread", 153, "ioi"),
        ("pwrite", 154, "ibi"),
        ("lseek", 199, "iii"),
        ("truncate", 200, "si"),
        ("ftruncate", 201, "ii"),
        ("fchdir", 13, "i"),
    ];

    const DATA: u64 = 0x1_0000_0000;
    const SIZE: u64 = 0x1_0000;
    /// 読む場所の始まり。
    const OUT: u64 = DATA + 0x8000;

    struct Guest {
        space: Space<VecRegion>,
        files: Files<InMemory>,
        host: FakeHost,
    }

    impl Guest {
        fn new() -> Guest {
            let mut space = Space::new(Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0, AddrWidth::Bits64, VecRegion::default()).unwrap();
            space.place(DATA, DATA + SIZE, Prot::READ_WRITE, &[]).unwrap().unwrap();
            Guest { space, files: files(), host: FakeHost::new(Behavior::default()) }
        }

        fn call(&mut self, number: u32, arguments: &[u64]) -> Result<Result<(u64, u64), u64>, End> {
            let mut cpu = Cpu::new(0x1000);
            cpu.set_reg(Reg::Rax, u64::from((2_u32 << 24).checked_add(number).unwrap()));
            cpu.set_reg(Reg::Rdx, 0x5555);
            for (reg, value) in [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8].into_iter().zip(arguments) {
                cpu.set_reg(reg, *value);
            }
            let outcome = Service { space: &mut self.space, files: &mut self.files, host: &mut self.host }.call(&mut cpu)?;
            assert_eq!(outcome, sake_mac::calls::Outcome::Continue);
            let (first, second) = (cpu.reg(Reg::Rax), cpu.reg(Reg::Rdx));
            Ok(if cpu.flags.any(Flags::CF) { Err(first) } else { Ok((first, second)) })
        }

        /// 列の一行を行い、macOS の答えの書き方にする。
        fn line(&mut self, words: &[&str]) -> String {
            let (name, number, kinds) = CALLS.into_iter().find(|(name, ..)| *name == words[0]).unwrap();
            let (mut arguments, mut at, mut words) = (Vec::new(), DATA, words[1..].iter());
            for kind in kinds.bytes() {
                let word = *words.next().unwrap();
                match kind {
                    b'i' => arguments.push(number_of(word)),
                    b'o' => arguments.extend([OUT, number_of(word)]),
                    _ => {
                        let text = if word == "''" { "" } else { word };
                        assert!(self.space.write(at, format!("{text}\0").as_bytes()).unwrap());
                        arguments.push(at);
                        at = at.checked_add(0x1000).unwrap();
                        if kind == b'b' {
                            arguments.push(text.len().try_into().unwrap());
                        }
                    }
                }
            }
            match self.call(number, &arguments) {
                Err(end) => format!("{end:?}"),
                Ok(Err(errno)) => format!("errno {errno}"),
                Ok(Ok((first, second))) if name == "pipe" => format!("{first} {second}"),
                Ok(Ok((first, 0))) if kinds.contains('o') => {
                    let mut out = vec![0; first.try_into().unwrap()];
                    assert!(self.space.read(OUT, &mut out).unwrap());
                    format!("{first} {}", hex(&out))
                }
                Ok(Ok((first, 0))) => first.cast_signed().to_string(),
                Ok(Ok(other)) => format!("RDX が 0 でない {other:x?}"),
            }
        }
    }

    fn number_of(word: &str) -> u64 {
        let (digits, negative) = word.strip_prefix('-').map_or((word, false), |digits| (digits, true));
        let (digits, base) = match digits.strip_prefix("0x") {
            Some(digits) => (digits, 16),
            None if digits.len() > 1 && digits.starts_with('0') => (digits, 8),
            None => (digits, 10),
        };
        let size = u64::from_str_radix(digits, base).unwrap();
        if negative { size.wrapping_neg() } else { size }
    }

    #[test]
    fn every_call_answers_as_macos_did() {
        let (mut cases, mut wrong) = (0, Vec::new());
        for suite in SUITES {
            let (mut guest, mut case) = (Guest::new(), "");
            for line in suite.lines() {
                if let Some(name) = line.strip_prefix("case ") {
                    // (アドレス空間は使い回し、ファイルと記述子だけを新しくする)
                    guest.files = files();
                    case = name;
                    cases += 1;
                    continue;
                }
                let (operation, expected) = line.split_once(" = ").unwrap();
                let words: Vec<&str> = operation.split_ascii_whitespace().collect();
                // (stat の答えの形は、時刻を持つファイルの層で確かめる)
                if words[0].ends_with("stat") {
                    continue;
                }
                let answer = guest.line(&words);
                if answer != expected {
                    wrong.push(format!("{case}: {operation}: {answer} (macOS は {expected})"));
                }
            }
        }
        assert_eq!(cases, 14_509);
        assert!(wrong.is_empty(), "{} 件: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
    }

    #[test]
    fn unknown_calls_stop_with_their_number() {
        let mut guest = Guest::new();
        assert_eq!(guest.call(999, &[]), Err(End::Unsupported(Unsupported::Call(0x200_03E7))));
        assert_eq!(guest.call(1 << 24, &[]), Err(End::Unsupported(Unsupported::Call(3 << 24))));
        // 引数で番号を渡す形でも同じ番号
        assert_eq!(guest.call(0, &[999]), Err(End::Unsupported(Unsupported::Call(0x200_03E7))));
        assert_eq!(guest.call(0, &[60, 0o77]), Ok(Ok((0o22, 0))));
        assert_eq!(guest.call(3, &[0, OUT, 1]), Err(End::Unsupported(Unsupported::Use(3, Case::StandardInput))));
        assert_eq!(guest.call(5, &[DATA, 0x10]), Err(End::Unsupported(Unsupported::Use(5, Case::Flags))));
        assert_eq!(guest.call(12, &[0]), Err(End::Unsupported(Unsupported::Use(12, Case::Address))));
        // 種類の違う呼び出し (Mach)
        let mut cpu = Cpu::new(0);
        cpu.set_reg(Reg::Rax, 0x100_001A);
        let end = Service { space: &mut guest.space, files: &mut guest.files, host: &mut guest.host }.call(&mut cpu);
        assert_eq!(end, Err(End::Unsupported(Unsupported::Call(0x100_001A))));
    }

    fn program(code: &[u8], registers: &[(usize, u64)]) -> Vec<u8> {
        sake_testkit::mac::program(code, registers).unwrap()
    }

    #[test]
    fn answers_reach_the_right_registers_and_outlets() {
        let mut guest = Guest::new();
        assert!(guest.space.write(DATA, b".\0abc").unwrap());
        // ディレクトリを開き、その記述子で入る (O_DIRECTORY)
        assert_eq!(guest.call(5, &[DATA, 0x10_0000]), Ok(Ok((3, 0))));
        assert_eq!(guest.call(13, &[3]), Ok(Ok((0, 0))));
        assert_eq!(guest.call(13, &[4]), Ok(Err(9)));
        // 向きの合わない標準の記述子
        assert_eq!(guest.call(4, &[0, DATA, 5]), Ok(Err(9)));
        assert_eq!(guest.call(3, &[1, OUT, 5]), Ok(Err(9)));
        assert_eq!(guest.call(4, &[1, DATA, 1]), Ok(Ok((1, 0))));
        assert_eq!(guest.call(4, &[2, DATA + 2, 3]), Ok(Ok((3, 0))));
        assert_eq!((guest.host.stdout(), guest.host.stderr()), (b".".as_slice(), b"abc".as_slice()));
        // どの版にも無い命令 (201 から) は断り、他の知らない命令は止まる
        for (fd, error) in [(3, 25), (5, 9)] {
            assert_eq!(guest.call(92, &[fd, 201, 0]), Ok(Err(error)));
            assert_eq!(guest.call(92, &[fd, 200, 0]), Err(End::Unsupported(Unsupported::Use(92, Case::Command))));
            let pipe = guest.call(42, &[]);
            assert!(pipe == Ok(Ok((4, 5))) || fd == 5, "{pipe:?}");
        }
        // 答えは CF だけを変える
        for (number, carry) in [(0x200_0006, Flags::CF), (0x200_003C, 0)] {
            let mut cpu = Cpu::new(0);
            cpu.set_reg(Reg::Rax, number);
            cpu.set_reg(Reg::Rdi, 60);
            cpu.flags = Flags::from_bits(Flags::DF | Flags::ZF | Flags::CF);
            Service { space: &mut guest.space, files: &mut guest.files, host: &mut guest.host }.call(&mut cpu).unwrap();
            assert_eq!(cpu.flags, Flags::from_bits(Flags::DF | Flags::ZF | carry));
        }
    }

    #[test]
    fn a_transfer_takes_only_what_is_there() {
        let mut guest = Guest::new();
        let data: Vec<u8> = (0..=250).cycle().take(0x7000 * 2 + 5).collect();
        let length = u64::try_from(data.len()).unwrap();
        assert!(guest.space.write(DATA + 0x10, &data).unwrap());
        assert!(guest.space.write(DATA, b"f\0").unwrap());
        assert_eq!(guest.call(5, &[DATA, 0x202, 0o600]), Ok(Ok((3, 0))));
        // 長さの上限。無い番地へ届く長さは、ある所までしか用意せずに断る
        assert_eq!(guest.call(4, &[1, DATA, 0x8000_0000]), Ok(Err(22)));
        assert_eq!(guest.call(4, &[1, DATA, 0x7FFF_FFFF]), Ok(Err(14)));
        assert_eq!(guest.call(4, &[3, DATA + 0x10, length]), Ok(Ok((length, 0))));
        assert_eq!(guest.call(3, &[3, DATA, 0x8000_0000]), Ok(Err(22)));
        assert!(guest.space.write(DATA + 0x10, &vec![0; data.len()]).unwrap());
        assert_eq!(guest.call(153, &[3, DATA + 0x10, 0x7FFF_FFFF, 0]), Ok(Ok((length, 0))));
        let mut out = vec![0; data.len()];
        assert!(guest.space.read(DATA + 0x10, &mut out).unwrap());
        assert_eq!(out, data);
        // 終わりでは 0
        assert_eq!(guest.call(3, &[3, DATA, 0x7FFF_FFFF]), Ok(Ok((0, 0))));
        // 一切れ (64 KiB) より長い書き込み
        guest.space.place(DATA + SIZE, DATA + 3 * SIZE, Prot::READ_WRITE, &[9; 100]).unwrap().unwrap();
        assert_eq!(guest.call(4, &[1, DATA, 2 * SIZE + 3]), Ok(Ok((2 * SIZE + 3, 0))));
        let written = guest.host.stdout();
        assert_eq!((written.len(), &written[0x10..][..data.len()], &written[0x1_0000..][..101]), (0x2_0003, data.as_slice(), [&[9; 100][..], &[0]].concat().as_slice()));
    }

    /// `edi` の値で終わる: mov eax, 0x2000001; syscall。
    const EXIT: [u8; 7] = [0xB8, 1, 0, 0, 2, 0x0F, 5];

    #[test]
    fn the_registers_come_from_the_file() {
        // ファイルの順のレジスタの、命令での番号
        let numbers = [0_u8, 3, 1, 2, 7, 6, 5, 4, 8, 9, 10, 11, 12, 13, 14, 15];
        let values: Vec<(usize, u64)> = (0..16).filter(|index| *index != 7).map(|index| (index, 0x40 + u64::try_from(index).unwrap())).collect();
        for (index, value) in &values {
            // mov edi, <レジスタ>
            let number = numbers[*index];
            let mut code = vec![0x40 | number >> 3 << 2, 0x89, 0xC7 | (number & 7) << 3];
            code.extend(EXIT);
            assert_eq!(execute(&program(&code, &values)).0, End::Exited(u8::try_from(*value).unwrap()), "{index}");
        }
        // 割り込みの許可は、ファイルがどう決めても立つ (pushfq; pop rdi; shr edi, 9; and edi, 1)
        for flags in [0, 0x200] {
            assert_eq!(execute(&program(&[&[0x9C, 0x5F, 0xC1, 0xEF, 9, 0x83, 0xE7, 1][..], &EXIT].concat(), &[(17, flags)])).0, End::Exited(1));
        }
        // 引数の数 (mov edi, [rsp]) と、ファイルの決めた CF (sbb edi, edi)
        assert_eq!(execute(&program(&[&[0x8B, 0x3C, 0x24][..], &EXIT].concat(), &[])).0, End::Exited(1));
        assert_eq!(execute(&program(&[&[0x19, 0xFF][..], &EXIT].concat(), &[(17, 1)])).0, End::Exited(255));
        assert_eq!(execute(&program(&[&[0x19, 0xFF][..], &EXIT].concat(), &[(17, 0)])).0, End::Exited(0));
    }

    #[test]
    fn the_time_stamp_is_the_time_of_the_host() {
        const COST: u64 = 0x1_8765_4321;
        // nop; nop; nop; rdtsc; push rdx; push rax; mov edi, 1; mov rsi, rsp; mov edx, 16; mov eax, 0x2000004; syscall
        let code = [0x90, 0x90, 0x90, 0x0F, 0x31, 0x52, 0x50, 0xBF, 1, 0, 0, 0, 0x48, 0x89, 0xE6, 0xBA, 16, 0, 0, 0, 0xB8, 4, 0, 0, 2, 0x0F, 5];
        let mut host = FakeHost::new(Behavior { step_cost: Duration::from_nanos(COST), ..Behavior::default() });
        let options = Options { step_limit: 100, ..Options::default() };
        let outcome = run::run(&mut host, &mut Reference, &mut files(), &program(&[&code[..], &EXIT].concat(), &[]), CONTENTS, options);
        assert_eq!(outcome.end, End::Exited(1));
        let words: Vec<u64> = host.stdout().as_chunks::<8>().0.iter().map(|word| u64::from_le_bytes(*word)).collect();
        // EAX と EDX は下の 32 ビットだけで、合わせると今まで動いた命令の時間になる
        assert!(words.iter().all(|word| *word <= 0xFFFF_FFFF), "{words:x?}");
        assert_eq!(words[1] << 32 | words[0], 3 * COST);
    }

    #[test]
    fn traps_end_with_the_signal_xnu_chooses() {
        // mov rax, 正準でない番地
        let far = [0x48, 0xB8, 0, 0, 0, 0, 0, 0, 0, 0x80];
        let cases: [(&[u8], Signal); 14] = [
            (&[0x31, 0xC9, 0xF7, 0xF1], Signal::FloatingPoint),
            // 0 での割り算を知らせるようにした x87 (push 0x37B; fldcw [rsp]; fld1; fldz; fdivp; fwait)
            (&[0x68, 0x7B, 3, 0, 0, 0xD9, 0x2C, 0x24, 0xD9, 0xE8, 0xD9, 0xEE, 0xDE, 0xF9, 0x9B], Signal::FloatingPoint),
            (&[0x0F, 0x0B], Signal::IllegalInstruction),
            (&[0xCC], Signal::Trap),
            (&[0xCD, 3], Signal::Trap),
            (&[0xCD, 4], Signal::FloatingPoint),
            (&[0xCD, 0x20], Signal::Segmentation),
            (&[0xF4], Signal::Segmentation),
            // mov al, [rax]
            (&[&far[..], &[0x8A, 0]].concat(), Signal::Segmentation),
            // mov rsp, rax; pop rax
            (&[&far[..], &[0x48, 0x89, 0xC4, 0x58]].concat(), Signal::IllegalInstruction),
            // スタックの下の塞いだ所 (mov byte [rsp - 9 MiB], 0) と、その下
            (&[0xC6, 0x84, 0x24, 0, 0, 0x70, 0xFF, 0], Signal::Bus),
            (&[0xC6, 0x84, 0x24, 0, 0, 0xF0, 0xFB, 0], Signal::Segmentation),
            // 実行できないスタックへ飛ぶ (jmp rsp)
            (&[0xFF, 0xE4], Signal::Bus),
            // 自分のコードへ書く (mov byte [rip], 0)
            (&[0xC6, 5, 0, 0, 0, 0, 0], Signal::Bus),
        ];
        for (code, signal) in cases {
            assert_eq!(execute(&program(code, &[])).0, End::Signaled(signal), "{code:x?}");
        }
        assert_eq!(execute(&program(&[0xCD, 0x80], &[])).0, End::Unsupported(Unsupported::Interrupt(0x80)));
    }

    #[test]
    fn a_failed_start_changes_nothing_for_the_next() {
        let file = program(&[&[0x31, 0xFF][..], &EXIT].concat(), &[]);
        let (mut host, mut files) = (FakeHost::new(Behavior::default()), files());
        let before = files.clone();
        let mut ends = Vec::new();
        for count in 0..12 {
            for limits in [Limits::DEFAULT.with_mappings(count), Limits::DEFAULT.with_backings(count)] {
                let options = Options { step_limit: 1000, limits, slide: 0 };
                ends.push(run::run(&mut host, &mut Reference, &mut files, &file, CONTENTS, options).end);
                assert_eq!(files, before);
            }
        }
        assert!(ends.iter().all(|end| matches!(end, End::Aborted(Abort::Limit(_)) | End::Exited(0))), "{ends:?}");
        assert!(matches!(ends[0], End::Aborted(Abort::Limit(_))) && ends.last() == Some(&End::Exited(0)), "{ends:?}");
    }

    #[test]
    fn a_stack_too_long_is_refused() {
        let long = vec![b'a'; 1 << 20];
        let contents = Contents { path: b"a", arguments: &[&long], environment: &[] };
        assert_eq!(initial(1 << 40, None, contents), None);
        // 道の 24 バイト、引数の番地の 8 バイト、終わりの 0 を合わせて、ちょうど 1 MiB まで
        for (count, fits) in [(0x10_0000 - 33, true), (0x10_0000 - 32, false)] {
            let contents = Contents { arguments: &[&long[..count]], ..contents };
            assert_eq!(initial(1 << 40, None, contents).is_some(), fits);
        }
        assert_eq!(initial(64, None, CONTENTS), None);
        assert!(initial(1 << 40, None, CONTENTS).is_some());
    }

    proptest! {
        /// RSP から C のプログラムと同じに読めば、渡した引数と環境に戻る。
        #[test]
        fn the_stack_reads_back_as_given(
            arguments in prop::collection::vec(prop::collection::vec(1..=255_u8, 0..20), 0..6),
            environment in prop::collection::vec(prop::collection::vec(1..=255_u8, 0..20), 0..6),
            top in (1_u64 << 32)..(1 << 40),
            own in any::<bool>(),
        ) {
            let start = top.checked_sub(0x400_0000).unwrap();
            let (lent, around): (Vec<&[u8]>, Vec<&[u8]>) = (arguments.iter().map(Vec::as_slice).collect(), environment.iter().map(Vec::as_slice).collect());
            let taken = own.then_some(Taken { size: 0x80_0000, start });
            let Stack { pointer, bytes } = initial(top, taken, Contents { path: b"/a", arguments: &lent, environment: &around }).unwrap();
            prop_assert_eq!(top.checked_sub(pointer), Some(u64::try_from(bytes.len()).unwrap()));
            prop_assert_eq!(top.wrapping_sub(pointer) % 8, 0);
            let from = |at: u64| &bytes[usize::try_from(at.checked_sub(pointer).unwrap()).unwrap()..];
            let word = |at: u64| u64::from_le_bytes(from(at)[..8].try_into().unwrap());
            let text = |at: u64| from(at).split(|byte| *byte == 0).next().unwrap().to_vec();
            prop_assert_eq!(word(pointer), u64::try_from(arguments.len()).unwrap());
            let mut words = (pointer..top).step_by(8).skip(1).map(word);
            let mut list = || words.by_ref().take_while(|word| *word != 0).map(text).collect::<Vec<_>>();
            prop_assert_eq!(list(), arguments);
            prop_assert_eq!(list(), environment);
            let mut apple = vec![b"executable_path=/a".to_vec()];
            if own {
                apple.push(format!("main_stack={top:#x},0x800000,{start:#x},0x4000000").into_bytes());
            }
            prop_assert_eq!(list(), apple);
        }
    }
}
