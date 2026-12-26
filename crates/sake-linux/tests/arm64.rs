//! Arm64 の Linux との照合。同じ実行ファイル・引数・入力の、本物の Arm の Linux での出力と終わり方を記録
//! (tests/arm64/native.txt) に持ち、どの機械でも sake の結果と比べる。Arm の Linux の上では、その機械で動かした結果
//! とも比べ、無作為な操作の並びも確かめる (CI のジョブ arm64)。記録を取り直すには、Arm の Linux で試験
//! this_machine_answers_like_sake を走らせ、できた target/tmp/arm64-native.txt を tests/arm64/native.txt に写す。

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
#[path = "real/program.rs"]
mod program;
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
mod real;

#[cfg(test)]
mod arm64 {
    use std::ffi::{CStr, CString};
    use std::fmt::Write as _;

    use proptest::prelude::*;
    use proptest::strategy::ValueTree as _;
    use proptest::test_runner::TestRunner;
    use sake_core::host::Clock as _;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_linux::disk::{Executable, home};
    use sake_linux::end::{End, Unsupported};
    use sake_linux::input::Whole;
    use sake_core::exec::{Reference, WideExecutor};
    use sake_arm64::Cpu;
    use sake_arm64::exec::Exit;
    use sake_jit::WideJit;
    use sake_linux::machine::{Arm64, I386};
    use sake_linux::run::{Options, run};
    use sake_linux::stack::{Contents, Identity};
    use sake_process::space::PAGE_BYTES;
    use sake_ssa::arm64::Arm64 as Isa;
    use sake_testkit::linux::arm64 as guests;
    use sake_wasm::dispatch::Limits as Blocks;
    use sake_wasm::wide::dispatch::{Profile, WideTranslator};
    use sake_wasmi::wide::Wasmi;

    /// 本物の Arm の Linux での結果。
    const RECORD: &str = include_str!("arm64/native.txt");
    /// 命令の数の上限。
    const STEPS: u64 = 50_000_000;
    /// 環境。
    const ENVIRONMENT: [(&str, &str); 2] = [("LANG", "C"), ("LONG", "とても長い値 0123456789 0123456789 0123456789")];
    /// 記録では、これより長い出力は長さと FNV-1a の値だけを残す。
    const SHOWN: usize = 4000;

    /// 一つの実行。
    struct Case {
        name: String,
        /// 実行ファイルを置く名前 (最初のスタックに載る)。
        path: String,
        exe: &'static [u8],
        arguments: Vec<&'static str>,
        input: Vec<u8>,
    }

    fn case(program: &str, exe: &'static [u8], arguments: &[&'static str], input: &[u8]) -> Case {
        Case { name: format!("{program} {arguments:?}"), path: format!("/tmp/sake-arm64/{program}"), exe, arguments: arguments.to_vec(), input: input.to_vec() }
    }

    /// 出力の見せ方。`limit` より長ければ、長さと値だけ。
    fn shown(bytes: &[u8], limit: usize) -> String {
        if bytes.len() <= limit {
            return format!("\"{}\"", bytes.escape_ascii());
        }
        let hash = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01B3));
        format!("{} バイト {hash:016x}", bytes.len())
    }

    /// 記録の中の一つの実行の形。
    fn entry(limit: usize, name: &str, identity: Identity, end: &str, out: &[u8], err: &[u8]) -> String {
        let Identity { user, group, process, parent, .. } = identity;
        format!("case {name}\nidentity {user} {group} {process} {parent}\nend {end}\nout {}\nerr {}\n", shown(out, limit), shown(err, limit))
    }

    /// 参照実行器で動かした終わり方と、標準出力と標準エラー。
    fn sake(case: &Case, identity: Identity) -> (End, Vec<u8>, Vec<u8>) {
        let (end, _, out, err) = on(&mut Reference, case, identity);
        (end, out, err)
    }

    /// 冷たい入口へ `cold` 回入るまで訳さない、wasmi で動かす翻訳。
    fn translated(cold: u32) -> WideJit<Isa, Wasmi<Isa>> {
        WideJit(WideTranslator::new(Wasmi::new().unwrap(), Profile { translate_after: cold, ..Profile::OPTIMIZING }, Blocks::DEFAULT))
    }

    /// `executor` で動かした終わり方と、命令の数と、標準出力と標準エラー。
    fn on<X: WideExecutor<Cpu, Exit = Exit>>(executor: &mut X, case: &Case, identity: Identity) -> (End, u64, Vec<u8>, Vec<u8>) {
        let owned = |text: &str| CString::new(text).unwrap();
        let words: Vec<CString> = std::iter::once(owned(&case.path)).chain(case.arguments.iter().map(|text| owned(text))).collect();
        let words: Vec<&CStr> = words.iter().map(CString::as_c_str).collect();
        let environment = ENVIRONMENT.map(|(name, value)| owned(&format!("{name}={value}")));
        let environment = environment.each_ref().map(CString::as_c_str);
        let contents = Contents { path: words[0], arguments: &words, environment: &environment, identity };
        let mut host = FakeHost::new(Behavior::default());
        let mut disk = home(identity, host.wall(), Executable { name: contents.path, contents: case.exe }).unwrap();
        let outcome = run(&mut host, &mut Whole(&case.input), &mut disk, Arm64::new(executor), contents, Options { step_limit: STEPS, ..Options::default() });
        (outcome.end, outcome.steps, host.stdout().to_vec(), host.stderr().to_vec())
    }

    /// 終わり方の見せ方。
    fn ending(end: &End) -> String {
        match end {
            End::Exited(code) => format!("exit {code}"),
            End::Signaled(signal) => format!("signal {}", signal.number()),
            End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_) => format!("{end:x?}"),
        }
    }

    /// fork・wait4 の場面は、本物の Linux と照合している i386 の実行 (tests/native) と同じ出力と終わり方になる。
    #[test]
    fn arm64_processes_behave_like_the_i386_ones() {
        for scene in ["basic", "memory", "files", "tree", "many", "spin", "killed", "ids", "orphan", "exec", "held", "borrowed", "piped", "broken", "sleepers", "timed", "devices"] {
            let identity = Identity { user: 1000, group: 1000, process: 2, parent: 1, process_group: 1, session: 1 };
            let (end, out, err) = sake(&case("process", guests::PROCESS, &[scene], &[]), identity);
            let mut host = FakeHost::new(Behavior::default());
            let path = c"/tmp/sake-arm64/process";
            let argument = CString::new(scene).unwrap();
            let contents = Contents { path, arguments: &[path, &argument], environment: &[], identity };
            let mut disk = home(identity, host.wall(), Executable { name: path, contents: sake_testkit::linux::PROCESS }).unwrap();
            let other = run(&mut host, &mut Whole(&[]), &mut disk, I386::new(&mut Reference), contents, Options { step_limit: STEPS, ..Options::default() });
            assert_eq!((ending(&end), &out, &err), (ending(&other.end), &host.stdout().to_vec(), &host.stderr().to_vec()), "{scene}: {}", String::from_utf8_lossy(&out));
            assert!(!out.is_empty(), "{scene}");
        }
    }

    fn words(operations: &[impl AsRef<[u64]>]) -> Vec<u8> {
        operations.iter().flat_map(|operation| operation.as_ref().iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).collect()
    }

    const PAGE: u64 = PAGE_BYTES;
    /// 利用者の番地の終わり、mmap の下へ向かう始まり、ゲストの実行ファイルの置かれる範囲。
    const END: u64 = 1 << 48;
    const BASE: u64 = END - (128 << 20);
    const IMAGE: std::ops::Range<u64> = 0x20_0000..0x27_0000;
    const HUGE: u64 = 2 << 20;

    /// `count` ページの長さ。
    const fn pages(count: u64) -> u64 {
        PAGE.wrapping_mul(count)
    }

    /// メモリの操作の並び (guest/linux/memory.c)。番地は、互いに重なりやすい所を選ぶ。
    fn memory_operations() -> impl Strategy<Value = Vec<[u64; 6]>> {
        let tagged = prop_oneof![12 => Just(0u64), 1 => 1u64..128];
        let address = (prop_oneof![
            6 => (0u64..24).prop_map(|page| pages(page).wrapping_add(0x5000_0000_0000)),
            4 => (1u64..40).prop_map(|page| BASE.wrapping_sub(pages(page))),
            2 => (1u64..5).prop_map(|page| BASE.wrapping_sub(HUGE.wrapping_mul(page))),
            1 => Just(0u64),
            2 => prop::sample::select(vec![0x1000, 0x7000, 0x8000, 0x1_0000, 0x5000_0000_0123, END - PAGE, END, END + PAGE, 1 << 55, 0xFFFF_0000_0000_0000, u64::MAX - 0xFFF, u64::MAX, IMAGE.start, IMAGE.end]),
            1 => (0u64..64).prop_map(|page| END.wrapping_sub(pages(page))),
        ], tagged).prop_map(|(at, tag)| if at < END { at | tag << 56 } else { at });
        let len = prop_oneof![
            6 => 1u64..0x6000,
            4 => (1u64..8).prop_map(pages),
            2 => (1u64..4).prop_map(|page| HUGE.wrapping_mul(page)),
            1 => Just(0u64),
            1 => prop::sample::select(vec![0x4000_0000, END, END - PAGE, 1 << 33, 1 << 40, 1 << 55, u64::MAX - 0xFFE, u64::MAX - 0xFFF, u64::MAX]),
        ];
        // 実行だけの権限 (4) は、読めなくする CPU とそうでない CPU がある。16 と 32 (BTI と MTE) も CPU で違う。
        let bits = prop_oneof![12 => 0u64..16, 1 => prop::sample::select(vec![1u64 << 32 | 1, 0x40, 1 << 63])].prop_map(|bits| if bits & 7 == 4 { bits | 1 } else { bits });
        let flags = prop_oneof![
            6 => Just(0x22u64),
            2 => Just(0x21u64),
            4 => Just(0x32u64),
            3 => Just(0x10_0022u64),
            1 => prop::sample::select(vec![0x20, 0x23, 0x2F, 0x30, 0x2, 0x1, 0x12, 0x4022, 0x8022, 0x2_0022, 1 << 32 | 0x22]),
        ];
        let file = prop_oneof![6 => Just(u64::MAX), 1 => 0u64..4, 1 => Just(1u64 << 32)];
        let operation = prop_oneof![
            5 => (address.clone(), len.clone(), bits.clone(), flags, file).prop_map(|(at, len, bits, flags, file)| {
                // パイプの、実行できる対応づけと MAP_SHARED_VALIDATE は、Linux の版で答えが違う (sake は扱わない使い方として止める)。
                let anonymous = flags & 0x20 != 0;
                let flags = if !anonymous && flags & 0xF == 3 { flags & !1 } else { flags };
                // ゲスト自身とスタックを置き換えない。
                let replaces = flags & 0x10 != 0 && (at < IMAGE.end && at.saturating_add(len) > IMAGE.start || at > END - (1 << 20) && at < END);
                let flags = if replaces { flags & !0x10 } else { flags };
                [0, at, len, if anonymous { bits } else { bits & !4 }, flags, file]
            }),
            3 => (address.clone(), len.clone()).prop_map(|(at, len)| [1, at & !0xFFF | at & 0x100, len, 0, 0, 0]),
            3 => (address.clone(), len, prop_oneof![9 => bits, 1 => Just(0x300_0001u64)]).prop_map(|(at, len, bits)| [2, at, len, bits, 0, 0]),
            2 => prop_oneof![9 => 0u64..0x8000, 1 => 0u64..1 << 30, 1 => prop::sample::select(vec![1u64 << 33, 1 << 40, 1 << 47])].prop_map(|by| [3, by, 0, 0, 0, 0]),
            3 => address.clone().prop_map(|at| [4, at, 0, 0, 0, 0]),
            3 => address.prop_map(|at| [if IMAGE.contains(&at) || (END - (1 << 20)..END).contains(&at) { 4 } else { 5 }, at, 0, 0, 0, 0]),
        ];
        prop::collection::vec(operation, 1..32)
    }

    /// シグナルの設定と ppoll の操作の並び (guest/linux/signal.c)。
    fn signal_operations() -> impl Strategy<Value = Vec<[u64; 10]>> {
        let signal = prop_oneof![6 => prop::sample::select(vec![11u64, 13]), 3 => 0u64..68, 1 => any::<u64>()];
        let place = || prop_oneof![4 => Just(0u64), 6 => 1u64..3, 1 => 3u64..5];
        let len = || prop_oneof![9 => Just(8u64), 1 => prop::sample::select(vec![0u64, 4, 16, u64::MAX, 1 << 32 | 8])];
        let word = || prop_oneof![3 => 0u64..3, 2 => any::<u64>(), 1 => prop::sample::select(vec![1u64 << 10, 0x0400_0000, 0x1400_0000, 0x1C00_0004, 1 << 31, 1 << 31 | 1, 1 << 31 | 2, 1 << 32])];
        let size = prop_oneof![3 => Just(8192u64), 2 => 5112u64..5128, 1 => 2040u64..2056, 1 => any::<u64>()];
        let start = prop_oneof![2 => Just(u64::MAX), 1 => any::<u64>(), 1 => Just(0u64)];
        let descriptor = || prop_oneof![6 => 0u64..3, 1 => 3u64..90, 1 => Just(u64::MAX)];
        let events = || prop_oneof![2 => Just(0u64), 2 => Just(1u64), 2 => Just(4u64), 2 => 0u64..0x1_0000];
        let operation = prop_oneof![
            4 => (signal, place(), place(), [word(), word(), word(), word()], len()).prop_map(|(signal, new, old, [a, b, c, d], len)| [0, signal, new, old, a, b, c, d, 0, len]),
            3 => (prop_oneof![9 => 0u64..3, 1 => any::<u64>()], place(), place(), word(), len()).prop_map(|(how, new, old, mask, len)| [1, how, new, old, mask, 0, 0, 0, 0, len]),
            3 => (place(), place(), start, word(), size).prop_map(|(new, old, start, flags, size)| [2, 0, new, old, start, flags, size, 0, 0, 0]),
            3 => (prop_oneof![8 => 0u64..4, 1 => 1023u64..1027, 1 => any::<u64>()], prop_oneof![9 => Just(0u64), 1 => 3u64..5], (descriptor(), events(), descriptor(), events()), 0u64..3)
                .prop_map(|(count, new, (a, b, c, d), timeout)| [3, count, new, 0, a, b, c, d, 0, timeout]),
            1 => Just([4u64, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        ];
        prop::collection::vec(operation, 1..16)
    }

    /// 記録にある実行の全て。どの機械でも同じ並びになる (無作為な並びは、決まった種から作る)。
    fn cases() -> Vec<Case> {
        let numbers = |count: u32| (0..count).map(|n| (n.wrapping_mul(2_654_435_761) % 100_003).to_string()).collect::<Vec<_>>().join("\n");
        let bytes: Vec<u8> = (0..20_000u32).flat_map(|n| n.wrapping_mul(31).to_le_bytes()).take(50_000).collect();
        let mut cases = vec![
            case("echo", guests::ECHO, &["hello", "", "sake  linux", "日本語"], b""),
            case("echo", guests::ECHO, &[], b""),
            case("cat", guests::CAT, &[], &bytes),
            case("sort", guests::SORT, &[], numbers(5000).as_bytes()),
            case("stack", guests::STACK, &[], b""),
            case("stack", guests::STACK, &["one", "", "three", "とても長い引数"], b""),
            case("startup", guests::STARTUP, &[], b""),
            case("runtime", guests::RUNTIME, &[], b""),
        ];
        for name in [
            "read-null", "write-constant", "run-stack", "undefined", "breakpoint", "breakpoint-1000", "halt", "privileged", "crooked-code", "crooked-stack", "crooked-exclusive",
            "tagged", "high", "divide", "deep", "endless", "far-below-stack", "beyond-stack-limit", "call-into-growth", "exit", "nothing",
        ] {
            cases.push(case("fault", guests::FAULT, &[name], b""));
        }
        for name in [
            "write-over-end", "write-short-over-end", "write-nowhere", "write-nothing-nowhere", "write-input", "write-closed",
            "writev", "writev-over-end", "writev-none", "writev-many", "writev-negative-count", "writev-negative-len", "writev-nowhere", "writev-closed",
            "readv-output", "readv", "read-over-end", "read-short-over-end", "read-nowhere", "read-nothing-nowhere", "read-output", "read-to-end",
            "write-past", "write-nothing-past", "write-to-last", "write-tagged", "write-wrapping", "read-past", "read-nothing-past", "read-tagged", "read-wrapping",
            "writev-past", "writev-past-alone", "writev-long-alone", "writev-long", "readv-past", "random-past", "random-wrapping", "uname-past", "uname-tagged",
        ] {
            cases.push(case("transfer", guests::TRANSFER, &[name], &bytes));
        }
        let mut runner = TestRunner::deterministic();
        for at in 0..60 {
            let operations = memory_operations().new_tree(&mut runner).unwrap().current();
            let (name, exe) = if at % 2 == 0 { ("memory", guests::MEMORY) } else { ("memory-unmarked", guests::MEMORY_UNMARKED) };
            cases.push(Case { name: format!("{name} {at}"), ..case(name, exe, &[], &words(&operations)) });
        }
        for at in 0..60 {
            let operations = signal_operations().new_tree(&mut runner).unwrap().current();
            cases.push(Case { name: format!("signal {at}"), ..case("signal", guests::SIGNAL, &[], &words(&operations)) });
        }
        cases
    }

    /// 記録を、実行の名前ごとの並びに分ける。
    fn recorded() -> Vec<(&'static str, Identity, &'static str)> {
        RECORD.split_inclusive("\n\n").map(|block| {
            let block = block.trim_end_matches('\n');
            let mut lines = block.lines();
            let name = lines.next().and_then(|line| line.strip_prefix("case ")).unwrap();
            let identity: Vec<u32> = lines.next().and_then(|line| line.strip_prefix("identity ")).unwrap().split(' ').map(|text| text.parse().unwrap()).collect();
            let [user, group, process, parent] = identity[..] else { panic!("識別が四つでない: {name}") };
            (name, Identity { user, group, process, parent, process_group: parent, session: parent }, block)
        }).collect()
    }

    /// ゲストの関数が処理する失敗は、名前を付けて止まる。
    const fn is_handled(end: &End) -> bool {
        matches!(end, End::Unsupported(Unsupported::Handler { .. }))
    }

    #[test]
    fn programs_end_like_linux() {
        let (cases, records) = (cases(), recorded());
        let names: Vec<&str> = cases.iter().map(|case| case.name.as_str()).collect();
        assert_eq!(names, records.iter().map(|(name, _, _)| *name).collect::<Vec<_>>(), "記録を取り直す (このファイルの頭)");
        let mut wrong = String::new();
        let mut handled = 0usize;
        for (case, (_, identity, wanted)) in cases.iter().zip(records) {
            let (end, out, err) = sake(case, identity);
            if is_handled(&end) {
                handled += 1;
                continue;
            }
            let seen = entry(SHOWN, &case.name, identity, &ending(&end), &out, &err);
            if seen.trim_end() != wanted {
                write!(wrong, "sake:\n{seen}Linux:\n{wanted}\n\n").unwrap();
            }
        }
        assert!(wrong.is_empty(), "{wrong}");
        assert!(handled < 20, "ゲストの関数が処理する失敗が多すぎる: {handled}");
    }

    /// 記録にある実行の全てを、全てのブロックを訳した翻訳と、冷たい所を参照実行器に任せる製品の形の翻訳で動かしても、終わり方・命令の数・
    /// 出力は参照実行器と同じ (参照実行器の答えは Linux の記録と同じ)。
    #[test]
    fn translated_arm64_programs_end_as_the_reference() {
        let identity = Identity { user: 1000, group: 1000, process: 7, parent: 1, process_group: 1, session: 1 };
        let mut runs = [translated(0), translated(Profile::OPTIMIZING.translate_after)];
        for case in cases() {
            let expected = on(&mut Reference, &case, identity);
            for run in &mut runs {
                assert_eq!(on(run, &case, identity), expected, "{}", case.name);
            }
        }
        for run in runs {
            let stats = run.0.stats();
            eprintln!("{stats:?}");
        }
    }

    /// この機械の Arm の Linux で動かす。
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    mod native {
        use std::os::unix::fs::PermissionsExt as _;
        use std::path::Path;

        use super::*;
        use crate::program::{compile, ended};
        use crate::real::{Ended, Finish, Tried};

        /// PT_INTERP のある実行ファイルと static PIE の置き方と、動的リンカを開けないときの失敗は、この機械の Linux の通り。
        #[test]
        fn arm64_dynamic_programs_start_like_linux() {
            let scratch = sake_harness::Scratch::new("arm64").unwrap();
            let name = |file: &str| scratch.path().join(file).to_str().unwrap().to_owned();
            let interpreted = |loader: &str| sake_testkit::linux::interpreted(guests::DYNAMIC, loader).unwrap();
            let text = b"not an ELF file, but long enough to be read as a header of one..........".to_vec();
            let mut files: Vec<(String, Vec<u8>)> = vec![(name("loader"), guests::LOADER.to_vec()), (name("text"), text)];
            files.push((name("good"), interpreted(&name("loader"))));
            files.push((name("missing"), interpreted(&name("nothing"))));
            files.push((name("unreadable"), interpreted(&name("text"))));
            files.push((name("still"), guests::STATIC_PIE.to_vec()));
            for (path, contents) in &files {
                std::fs::write(path, contents).unwrap();
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            let (missing, unreadable, still) = (name("missing"), name("unreadable"), name("still"));
            for (path, arguments) in [(name("good"), vec![]), (still.clone(), vec![]), (name("good"), vec![missing.as_str(), unreadable.as_str(), still.as_str()])] {
                let Ended { end, out, identity, .. } = ended("aarch64", &path, &arguments, &ENVIRONMENT, b"").unwrap();
                assert!(matches!(end, Finish::Exited(42)), "{path}: {}", String::from_utf8_lossy(&out));
                let words: Vec<CString> = std::iter::once(path.as_str()).chain(arguments.iter().copied()).map(|text| CString::new(text).unwrap()).collect();
                let words: Vec<&CStr> = words.iter().map(CString::as_c_str).collect();
                let environment = ENVIRONMENT.map(|(name, value)| CString::new(format!("{name}={value}")).unwrap());
                let environment = environment.each_ref().map(CString::as_c_str);
                let mut host = FakeHost::new(Behavior::default());
                let program = files.iter().find(|(at, _)| *at == path).unwrap();
                let mut disk = home(identity, host.wall(), Executable { name: words[0], contents: &program.1 }).unwrap();
                for (at, contents) in files.iter().filter(|(at, _)| *at != path) {
                    disk.host_put(at.as_bytes(), sake_linux::disk::Hosted::Program(contents)).unwrap();
                }
                let contents = Contents { path: words[0], arguments: &words, environment: &environment, identity };
                let outcome = run(&mut host, &mut Whole(&[]), &mut disk, Arm64::new(&mut Reference), contents, Options { step_limit: STEPS, ..Options::default() });
                assert_eq!((ending(&outcome.end), String::from_utf8_lossy(host.stdout())), ("exit 42".to_owned(), String::from_utf8_lossy(&out)), "{path}");
            }
        }

        /// `case` を、どの機械でも同じ条件の Linux で動かした記録の形と、そのときの識別。
        fn native(case: &Case, limit: usize) -> Tried<(String, Identity)> {
            let Ended { end, out, err, identity } = ended("aarch64", &case.path, &case.arguments, &ENVIRONMENT, &case.input)?;
            let end = match end {
                Finish::Exited(code) => format!("exit {code}"),
                Finish::Signaled(signal) => format!("signal {signal}"),
                Finish::Other(status) => status,
            };
            Ok((entry(limit, &case.name, identity, &end, &out, &err), identity))
        }

        /// `exe` を、記録と同じ場所に置く。
        fn place(path: &str, exe: &[u8]) -> Tried<()> {
            std::fs::create_dir_all("/tmp/sake-arm64")?;
            let fresh = format!("{path}.{}", std::process::id());
            std::fs::write(&fresh, exe)?;
            std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755))?;
            Ok(std::fs::rename(fresh, path)?)
        }

        /// この機械の Linux と sake の、記録の形の結果。ゲストの関数が処理する失敗なら無い。
        fn both(case: &Case) -> Tried<Option<(String, String)>> {
            let (wanted, identity) = native(case, usize::MAX)?;
            let (end, out, err) = sake(case, identity);
            Ok((!is_handled(&end)).then(|| (entry(usize::MAX, &case.name, identity, &ending(&end), &out, &err), wanted)))
        }

        /// 記録にある実行の全てを動かし、答えを target/tmp/arm64-native.txt に書き (記録の取り直しはこれを写す)、sake の答えと比べる。
        #[test]
        fn this_machine_answers_like_sake() {
            let cases = cases();
            let mut answers = String::new();
            for case in &cases {
                place(&case.path, case.exe).unwrap();
                answers += &native(case, SHOWN).unwrap().0;
                answers.push('\n');
            }
            std::fs::write(concat!(env!("CARGO_TARGET_TMPDIR"), "/arm64-native.txt"), &answers).unwrap();
            let mut wrong = String::new();
            for case in &cases {
                if let Some((seen, wanted)) = both(case).unwrap() && seen != wanted {
                    write!(wrong, "sake:\n{seen}Linux:\n{wanted}\n").unwrap();
                }
            }
            assert!(wrong.is_empty(), "{wrong}");
        }

        /// `input` を渡す、無作為な操作の実行。
        fn random(name: &str, exe: &'static [u8], input: Vec<u8>) -> Case {
            Case { name: name.to_owned(), path: format!("/tmp/sake-arm64/{name}-random"), exe, arguments: Vec::new(), input }
        }

        #[test]
        fn random_memory_operations_match_this_machine() {
            let programs = [("memory", guests::MEMORY), ("memory-unmarked", guests::MEMORY_UNMARKED)];
            for (name, exe) in programs {
                place(&random(name, exe, Vec::new()).path, exe).unwrap();
            }
            proptest!(ProptestConfig::with_cases(400), |(operations in memory_operations(), (name, exe) in prop::sample::select(programs.to_vec()))| {
                if let Some((seen, wanted)) = both(&random(name, exe, words(&operations))).unwrap() {
                    prop_assert_eq!(seen, wanted);
                }
            });
        }

        #[test]
        fn random_signal_operations_match_this_machine() {
            place(&random("signal", guests::SIGNAL, Vec::new()).path, guests::SIGNAL).unwrap();
            proptest!(ProptestConfig::with_cases(400), |(operations in signal_operations())| {
                let compared = both(&random("signal", guests::SIGNAL, words(&operations))).unwrap();
                prop_assume!(compared.is_some());
                let (seen, wanted) = compared.unwrap();
                prop_assert_eq!(seen, wanted);
            });
        }

        /// 標準ライブラリと musl の上の普通のコマンドが、この機械の Linux と同じ出力で終わる。
        #[test]
        fn a_command_on_a_real_runtime_runs_like_linux() {
            let path = concat!(env!("CARGO_TARGET_TMPDIR"), "/arm64-command");
            let exe: &'static [u8] = compile("aarch64-unknown-linux-musl", "runtime", Path::new(path)).unwrap().leak();
            let lines = (0..2_000u32).map(|n| (n.wrapping_mul(2_654_435_761) % 100_003).to_string()).collect::<Vec<_>>().join("\n");
            for (arguments, input) in [(vec!["one", "", "とても長い引数"], lines.as_bytes()), (Vec::new(), &b"b\n\na"[..])] {
                let case = Case { name: "command".to_owned(), path: path.to_owned(), exe, arguments, input: input.to_vec() };
                let (seen, wanted) = both(&case).unwrap().unwrap();
                assert!(wanted.contains("\nend exit 7\n"), "{wanted}");
                assert_eq!(seen, wanted);
            }
        }
    }
}
