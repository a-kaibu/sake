//! Arm64 の Linux との照合。同じ実行ファイル・引数・入力の、本物の Arm の Linux での出力と終わり方を記録
//! (tests/arm64/native.txt) に持ち、どの機械でも sake の結果と比べる。Arm の Linux の上では、その機械で動かした結果
//! とも比べ、無作為な操作の並びも確かめる (scripts/ci/arm64-linux.sh)。

#[cfg(test)]
mod arm64 {
    use std::ffi::{CStr, CString};
    use std::fmt::Write as _;

    use proptest::prelude::*;
    use proptest::strategy::ValueTree as _;
    use proptest::test_runner::TestRunner;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_linux::end::{End, Unsupported};
    use sake_linux::input::Whole;
    use sake_linux::machine::Arm64;
    use sake_linux::run::{Options, run};
    use sake_linux::signals::number;
    use sake_linux::stack::{Contents, Identity};
    use sake_testkit::linux::arm64 as guests;

    /// 本物の Arm の Linux での結果。
    const RECORD: &str = include_str!("arm64/native.txt");
    /// 命令の数の上限。
    const STEPS: u64 = 50_000_000;
    /// 環境。
    const ENVIRONMENT: [(&str, &str); 2] = [("LANG", "C"), ("LONG", "とても長い値 0123456789 0123456789 0123456789")];
    /// これより長い出力は、長さと FNV-1a の値だけを比べる。
    const SHOWN: usize = 20_000;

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

    /// 出力の見せ方。
    fn shown(bytes: &[u8]) -> String {
        if bytes.len() <= SHOWN {
            return format!("\"{}\"", bytes.escape_ascii());
        }
        let hash = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01B3));
        format!("{} バイト {hash:016x}", bytes.len())
    }

    /// 記録の中の一つの実行の形。
    fn entry(name: &str, identity: Identity, end: &str, out: &[u8], err: &[u8]) -> String {
        let Identity { user, group, process, parent } = identity;
        format!("case {name}\nidentity {user} {group} {process} {parent}\nend {end}\nout {}\nerr {}\n", shown(out), shown(err))
    }

    /// sake で動かした終わり方と、標準出力と標準エラー。
    fn sake(case: &Case, identity: Identity) -> (End, Vec<u8>, Vec<u8>) {
        let owned = |text: &str| CString::new(text).unwrap();
        let words: Vec<CString> = std::iter::once(owned(&case.path)).chain(case.arguments.iter().map(|text| owned(text))).collect();
        let words: Vec<&CStr> = words.iter().map(CString::as_c_str).collect();
        let environment = ENVIRONMENT.map(|(name, value)| owned(&format!("{name}={value}")));
        let environment = environment.each_ref().map(CString::as_c_str);
        let contents = Contents { path: words[0], arguments: &words, environment: &environment, identity };
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, &mut Whole(&case.input), Arm64::default(), case.exe, contents, Options { step_limit: STEPS, ..Options::default() });
        (outcome.end, host.stdout().to_vec(), host.stderr().to_vec())
    }

    /// 終わり方の見せ方。
    fn ending(end: &End) -> String {
        match end {
            End::Exited(code) => format!("exit {code}"),
            End::Signaled(signal) => format!("signal {}", number(*signal)),
            End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_) => format!("{end:x?}"),
        }
    }

    fn words(operations: &[impl AsRef<[u64]>]) -> Vec<u8> {
        operations.iter().flat_map(|operation| operation.as_ref().iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).collect()
    }

    const PAGE: u64 = 4096;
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
            1 => prop::sample::select(vec![0x4000_0000, END, END - PAGE, 1 << 55, u64::MAX - 0xFFE, u64::MAX - 0xFFF, u64::MAX]),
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
            2 => prop_oneof![9 => 0u64..0x8000, 1 => 0u64..1 << 30, 1 => Just(1u64 << 47)].prop_map(|by| [3, by, 0, 0, 0, 0]),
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
            (name, Identity { user, group, process, parent }, block)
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
        assert_eq!(names, records.iter().map(|(name, _, _)| *name).collect::<Vec<_>>(), "記録を取り直す (scripts/ci/arm64-linux.sh)");
        let mut wrong = String::new();
        let mut handled = 0usize;
        for (case, (_, identity, wanted)) in cases.iter().zip(records) {
            let (end, out, err) = sake(case, identity);
            if is_handled(&end) {
                handled += 1;
                continue;
            }
            let seen = entry(&case.name, identity, &ending(&end), &out, &err);
            if seen.trim_end() != wanted {
                write!(wrong, "sake:\n{seen}Linux:\n{wanted}\n\n").unwrap();
            }
        }
        assert!(wrong.is_empty(), "{wrong}");
        assert!(handled < 20, "ゲストの関数が処理する失敗が多すぎる: {handled}");
    }

    /// この機械の Arm の Linux で動かす。
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    mod native {
        use std::io::Write as _;
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        use std::os::unix::process::ExitStatusExt as _;
        use std::process::{Command, Stdio};

        use super::*;

        type Tried<T> = Result<T, Box<dyn std::error::Error>>;

        /// `case` を、どの機械でも同じ条件 (上限・既定のシグナルの処理・無作為化なし) の Linux で動かした記録の形と、そのときの識別。
        fn native(case: &Case) -> Tried<(String, Identity)> {
            let mut child = Command::new("/usr/bin/prlimit")
                .args(["--stack=8388608:", "--core=1:", "--nofile=1024:", "/usr/bin/env", "--default-signal", "/usr/bin/setarch", "aarch64", "-R", &case.path])
                .args(&case.arguments)
                .env_clear()
                .envs(ENVIRONMENT)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()?;
            let own = std::fs::metadata("/proc/self")?;
            let identity = Identity { user: own.uid(), group: own.gid(), process: child.id(), parent: std::process::id() };
            let mut stdin = child.stdin.take().ok_or("標準入力が無い")?;
            let output = std::thread::scope(|scope| {
                // 読まずに終わるゲストもあるので、書けなくてもよい。
                scope.spawn(move || drop(stdin.write_all(&case.input)));
                child.wait_with_output()
            })?;
            let end = match (output.status.code(), output.status.signal()) {
                (Some(code), _) => format!("exit {code}"),
                (None, Some(signal)) => format!("signal {signal}"),
                (None, None) => output.status.to_string(),
            };
            Ok((entry(&case.name, identity, &end, &output.stdout, &output.stderr), identity))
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
            let (wanted, identity) = native(case)?;
            let (end, out, err) = sake(case, identity);
            Ok((!is_handled(&end)).then(|| (entry(&case.name, identity, &ending(&end), &out, &err), wanted)))
        }

        /// 記録にある実行の全てを動かし、答えを target/tmp/arm64-native.txt に書き (記録の取り直しはこれを写す)、sake の答えと比べる。
        #[test]
        fn this_machine_answers_like_sake() {
            let cases = cases();
            let mut answers = String::new();
            for case in &cases {
                place(&case.path, case.exe).unwrap();
                answers += &native(case).unwrap().0;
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

        #[test]
        fn random_operations_match_this_machine() {
            for (name, exe) in [("memory", guests::MEMORY), ("memory-unmarked", guests::MEMORY_UNMARKED), ("signal", guests::SIGNAL)] {
                place(&format!("/tmp/sake-arm64/{name}-random"), exe).unwrap();
            }
            let random = |name: &str, exe, input| Case { name: name.to_owned(), path: format!("/tmp/sake-arm64/{name}-random"), exe, arguments: Vec::new(), input };
            proptest!(ProptestConfig::with_cases(400), |(operations in memory_operations(), marked in any::<bool>())| {
                let (name, exe) = if marked { ("memory", guests::MEMORY) } else { ("memory-unmarked", guests::MEMORY_UNMARKED) };
                if let Some((seen, wanted)) = both(&random(name, exe, words(&operations))).unwrap() {
                    prop_assert_eq!(seen, wanted);
                }
            });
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
            let source = concat!(env!("CARGO_MANIFEST_DIR"), "/../../guest/linux/runtime.rs");
            let built = Command::new("rustc")
                .args(["--edition=2024", "-Copt-level=2", "-Clinker=rust-lld", "-Ctarget-feature=+crt-static", "-Crelocation-model=static", "--target=aarch64-unknown-linux-musl", "-o", path, source])
                .output()
                .unwrap();
            assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
            let exe: &'static [u8] = std::fs::read(path).unwrap().leak();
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
