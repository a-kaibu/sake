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
    use kome::Duration;
    use sake_linux::disk::{Executable, home};
    use sake_linux::end::End;
    use sake_linux::input::Whole;
    use sake_core::exec::{Reference, WideExecutor};
    use sake_arm64::Cpu;
    use sake_arm64::exec::Exit;
    use sake_jit::WideJit;
    use sake_linux::machine::{Arm64, I386};
    use sake_linux::run::{Options, run};
    use sake_linux::stack::{Contents, Identity};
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
        // (命令の時間を進める。本物の機械では、起動からの時間は 0 にならない)
        let mut host = FakeHost::new(Behavior { step_cost: Duration::from_nanos(10), ..Behavior::default() });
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

    #[path = "operations.rs"]
    mod operations;
    use self::operations::{memory_operations, signal_operations, words};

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
        for scene in ["sent", "change", "memory", "instructions", "later", "alternate", "once", "overflow", "broken", "children", "maps"] {
            cases.push(case("caught", guests::CAUGHT, &[scene], b""));
        }
        for scene in ["calls", "rewritten", "requests", "writes", "stepped", "interrupted", "events"] {
            cases.push(case("ptracearm", guests::PTRACE, &[scene], b""));
        }
        for scene in ["queries", "errors", "data", "traps", "pointer", "killing", "strict", "threads", "unprivileged", "executing", "traced", "suspended", "notified", "orphaned"] {
            cases.push(case("seccomp", guests::SECCOMP, &[scene], b""));
        }
        for scene in ["registers", "watches", "breaks", "watching", "stepping", "breaking", "leaving"] {
            cases.push(case("watchpoint", guests::WATCHPOINT, &[scene], b""));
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

    #[test]
    fn programs_end_like_linux() {
        let (cases, records) = (cases(), recorded());
        let names: Vec<&str> = cases.iter().map(|case| case.name.as_str()).collect();
        assert_eq!(names, records.iter().map(|(name, _, _)| *name).collect::<Vec<_>>(), "記録を取り直す (このファイルの頭)");
        let mut wrong = String::new();
        for (case, (_, identity, wanted)) in cases.iter().zip(records) {
            let (end, out, err) = sake(case, identity);
            let seen = entry(SHOWN, &case.name, identity, &ending(&end), &out, &err);
            if seen.trim_end() != wanted {
                write!(wrong, "sake:\n{seen}Linux:\n{wanted}\n\n").unwrap();
            }
        }
        assert!(wrong.is_empty(), "{wrong}");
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
    #[path = "native.rs"]
    mod native;
}
