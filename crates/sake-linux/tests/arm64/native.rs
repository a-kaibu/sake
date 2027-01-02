//! この機械が Arm の Linux のときの照合。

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
            disk.host_put(at.as_bytes(), sake_linux::disk::Hosted::Program(contents, sake_linux::disk::Stamp::Now)).unwrap();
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

/// この機械の Linux と sake の、記録の形の結果。
fn both(case: &Case) -> Tried<(String, String)> {
    let (wanted, identity) = native(case, usize::MAX)?;
    let (end, out, err) = sake(case, identity);
    Ok((entry(usize::MAX, &case.name, identity, &ending(&end), &out, &err), wanted))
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
        let (seen, wanted) = both(case).unwrap();
        if seen != wanted {
            write!(wrong, "sake:\n{seen}Linux:\n{wanted}\n").unwrap();
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// guest/linux/process.c の場面。i386 の照合 (tests/native) と同じ並びで、同じ元の Arm64 の実行ファイルを動かす。
const SCENES: &str = "basic memory files tree many spin killed ids orphan old held vfork piped broken sleepers timed exec borrowed processes process_counts stats volumes \
    machine reports priorities schedules clock_adjustments io_priorities personas attributes advices memories events socket_events inet_events maps paths mount_table \
    absent statistics clones waits flushes locks allocations owners fifos stops places titles descriptors devlinks reports_on sockets pairs nodes naming listening \
    messages datagrams envelopes internet internet_talk internet_waiting internet_reuse internet_udp internet_table internet_names networks privileged device_commands \
    terminals terminal_jobs message_queues semaphores segments inotify listings rights peer_credentials shared_volume file_locks record_locks timed_polls resource_limits \
    stack_limit tcp_options pidfds file_size_limit memory_limit unnamed_files shared_files system_files route_tables interface_requests rings ring_times ring_polls \
    ring_sockets ring_events ring_files ring_buffers ring_links devices";

/// プロセスの場面の全てが、この機械の Linux と同じ出力と終わり方になる。違う場面は、最初に違う行をまとめて知らせる。
#[test]
fn processes_behave_like_this_machine() {
    place("/tmp/sake-arm64/process", guests::PROCESS).unwrap();
    let mut wrong = String::new();
    for scene in SCENES.split_whitespace() {
        let (seen, wanted) = both(&case("process", guests::PROCESS, &[scene], &[])).unwrap();
        // 識別の行は場面の名前と同じで、違いは出力と終わり方に出る。
        let differing = seen.replace("\\n", "\n").lines().zip(wanted.replace("\\n", "\n").lines()).enumerate().find(|(_, (a, b))| a != b).map(|(at, (a, b))| format!("{at} 行目: sake `{a}` Linux `{b}`"));
        match differing {
            Some(line) => writeln!(wrong, "{scene}: {line}").unwrap(),
            None if seen != wanted => writeln!(wrong, "{scene}: 行の数が違う").unwrap(),
            None => {}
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
        let (seen, wanted) = both(&random(name, exe, words(&operations))).unwrap();
        prop_assert_eq!(seen, wanted);
    });
}

#[test]
fn random_signal_operations_match_this_machine() {
    place(&random("signal", guests::SIGNAL, Vec::new()).path, guests::SIGNAL).unwrap();
    proptest!(ProptestConfig::with_cases(400), |(operations in signal_operations())| {
        let (seen, wanted) = both(&random("signal", guests::SIGNAL, words(&operations))).unwrap();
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
        let (seen, wanted) = both(&case).unwrap();
        assert!(wanted.contains("\nend exit 7\n"), "{wanted}");
        assert_eq!(seen, wanted);
    }
}
