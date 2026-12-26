//! 本物の macOS 26 の、実行ファイルの始め方と終わり方との照合。
//!
//! 実行ファイル 488 個 (sake-macho の tests/macos) は、読み込みから終わりまでをこの crate で動かし、出力と終わり方を比べる。

#[cfg(test)]
mod common;

#[cfg(test)]
mod macos {
    use kome::{Duration, Limits};
    use proptest::prelude::*;
    use sake_files::Time;
    use sake_core::exec::{Reference, WideExecutor};
    use sake_host_fake::{Behavior, FakeHost};
    use sake_jit::WideJit;
    use sake_mac::input::Whole;
    use sake_mac::end::{Case, End, Signal, Unsupported};
    use sake_guestmem::region::VecRegion;
    use sake_mac::run::{self, Options, Outcome, Process};
    use sake_mac::stack::{Contents, Stack, Taken, initial};
    use sake_macho::Refusal;
    use sake_process::abort::Abort;
    use sake_ssa::x64::X64;
    use sake_wasm::dispatch::Limits as Blocks;
    use sake_wasm::wide::dispatch::{Profile, WideTranslator};
    use sake_wasmi::wide::Wasmi;
    use sake_x64::Cpu;
    use sake_x64::exec::Exit;

    use crate::common::{files, hex};

    const CONTENTS: Contents<'static> = Contents { path: b"/private/tmp/a", arguments: &[b"/private/tmp/a"], environment: &[] };

    type Jit = WideJit<X64, Wasmi<X64>>;

    /// 翻訳したコードで動かす実行器。`cold` 回までは参照実行器で動かしてから翻訳する。
    fn translated(cold: u32) -> Jit {
        WideJit(WideTranslator::new(Wasmi::new().unwrap(), Profile { translate_after: cold, ..Profile::OPTIMIZING }, Blocks::DEFAULT))
    }

    /// `executor` で `steps` 個までの命令を実行した終わり方と出力。
    fn execute_with<X: WideExecutor<Cpu, Exit = Exit>>(executor: &mut X, file: &[u8], steps: u64) -> (Outcome, Vec<u8>) {
        let mut host = FakeHost::new(Behavior::default());
        let options = Options { step_limit: steps, ..Options::default() };
        let outcome = run::run(&mut host, &mut Whole(&[]), executor, &mut files(), file, CONTENTS, options);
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
        let file = sake_testkit::mac::float_loop().unwrap();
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

    fn program(code: &[u8], registers: &[(usize, u64)]) -> Vec<u8> {
        sake_testkit::mac::program(code, registers).unwrap()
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
        let outcome = run::run(&mut host, &mut Whole(&[]), &mut Reference, &mut files(), &program(&[&code[..], &EXIT].concat(), &[]), CONTENTS, options);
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

    /// 置いたメモリは 0 で始まり、書け、実行でき、外せる。許されないか何も無い番地に触れれば macOS のシグナルで終わる。
    #[test]
    fn a_program_uses_the_memory_it_asks_for() {
        // どれも mmap(0, 0x2000, 権限, MAP_PRIVATE | MAP_ANON, -1, 0) から始まり、置いた番地は RAX
        let cases: [(&[u8], u64, End); 6] = [
            // [rax+0x1FFF] = 5; edi = [rax+0x1FFF] + [rax]; exit
            (&[0x0F, 5, 0xC6, 0x80, 0xFF, 0x1F, 0, 0, 5, 0x0F, 0xB6, 0xB8, 0xFF, 0x1F, 0, 0, 0x40, 2, 0x38, 0xB8, 1, 0, 0, 2, 0x0F, 5], 3, End::Exited(5)),
            // [rax+0x2000] = 5
            (&[0x0F, 5, 0xC6, 0x80, 0, 0x20, 0, 0, 5], 3, End::Signaled(Signal::Segmentation)),
            // [rax] = 5; mprotect(rax, 0x2000, PROT_READ); al = [rbx]; [rbx] = 5
            (&[0x0F, 5, 0x48, 0x89, 0xC3, 0xC6, 3, 5, 0x48, 0x89, 0xC7, 0xBA, 1, 0, 0, 0, 0xB8, 0x4A, 0, 0, 2, 0x0F, 5, 0x8A, 3, 0xC6, 3, 5], 3, End::Signaled(Signal::Bus)),
            // [rax] = 5; munmap(rax, 0x2000); al = [rbx]
            (&[0x0F, 5, 0x48, 0x89, 0xC3, 0xC6, 3, 5, 0x48, 0x89, 0xC7, 0xB8, 0x49, 0, 0, 2, 0x0F, 5, 0x8A, 3], 3, End::Signaled(Signal::Segmentation)),
            // [rax] = ret; call rax; exit(7)
            (&RUN, 7, End::Exited(7)),
            (&RUN, 3, End::Signaled(Signal::Bus)),
        ];
        const RUN: [u8; 19] = [0x0F, 5, 0xC6, 0, 0xC3, 0xFF, 0xD0, 0xBF, 7, 0, 0, 0, 0xB8, 1, 0, 0, 2, 0x0F, 5];
        for (code, protection, end) in cases {
            let file = program(code, &[(0, 0x200_00C5), (4, 0), (5, 0x2000), (3, protection), (10, 0x1002), (8, u64::MAX), (9, 0)]);
            assert_eq!(execute(&file).0, end, "{code:x?}");
            assert_eq!(execute_with(&mut translated(0), &file, 100_000).0.end, end, "{code:x?}");
        }
        // スタックに実行の権限を足す: mprotect(rsp のページ, 0x1000, 7) (mov rdi, rsp; and rdi, -0x1000; syscall)
        let file = program(&[0x48, 0x89, 0xE7, 0x48, 0x81, 0xE7, 0, 0xF0, 0xFF, 0xFF, 0x0F, 5], &[(0, 0x200_004A), (5, 0x1000), (3, 7)]);
        assert_eq!(execute(&file).0, End::Unsupported(Unsupported::Use(74, Case::MaximumProtection)));
        // スタックの上端に何も無ければ、引数を置けずに終わる
        assert_eq!(execute(&program(&EXIT, &[(7, 0x7000_0000_0000)])).0, End::Signaled(Signal::Kill));
        // 権限を減らすのは、上限を知らなくてもできる: mprotect(rsp のページ, 0x1000, PROT_READ); al = [rsp]; [rsp] = al
        let code = [0x48, 0x89, 0xE7, 0x48, 0x81, 0xE7, 0, 0xF0, 0xFF, 0xFF, 0x0F, 5, 0x8A, 4, 0x24, 0x88, 4, 0x24];
        let file = program(&code, &[(0, 0x200_004A), (5, 0x1000), (3, 1)]);
        assert_eq!(execute(&file).0, End::Signaled(Signal::Bus));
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
                ends.push(run::run(&mut host, &mut Whole(&[]), &mut Reference, &mut files, &file, CONTENTS, options).end);
                // (終わりまで動いた実行は、ファイルの時刻の時計を進めている)
                let mut seen = files.clone();
                seen.set_now(Time::default());
                assert_eq!(seen, before);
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
        #![proptest_config(ProptestConfig::with_cases(200))]

        /// 壊れた実行ファイルも、始められないならその訳で終わり、始められるなら一つも命令を動かさずに待つ。kome の約束は破らない。
        #[test]
        fn a_program_starts_or_says_why(which in any::<prop::sample::Index>(), flips in prop::collection::vec((0usize..0x400, any::<u8>()), 0..4), cut in prop::option::of(0usize..0x2000), slide in prop_oneof![Just(Options::default().slide), (0u64..0x1_0000).prop_map(|pages| pages << 12), any::<u64>()]) {
            let all = sake_testkit::mac::files().unwrap();
            let (_, mut file, _) = all[which.index(all.len())].clone();
            for (at, value) in flips {
                if let Some(byte) = file.get_mut(at) {
                    *byte = value;
                }
            }
            file.truncate(cut.unwrap_or(file.len()));
            let options = Options { step_limit: 0, slide, ..Options::default() };
            let mut host = FakeHost::new(Behavior::default());
            let mut spaces = run::spaces(&mut host, VecRegion::default(), options.limits).unwrap();
            let loaded = Process::load(&mut spaces, &mut files(), &file, CONTENTS, options).map(|process| process.steps());
            let outcome = run::run(&mut FakeHost::new(Behavior::default()), &mut Whole(&[]), &mut Reference, &mut files(), &file, CONTENTS, options);
            prop_assert_eq!(outcome.steps, 0);
            match loaded {
                Ok(steps) => prop_assert_eq!((steps, outcome.end), (0, End::Aborted(Abort::StepLimit))),
                Err(end) => {
                    prop_assert!(!matches!(end, End::Aborted(Abort::Broken(_)) | End::Exited(_)));
                    prop_assert_eq!(outcome.end, end);
                }
            }
        }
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
