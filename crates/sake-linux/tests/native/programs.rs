//! 一つずつのプログラムの出力と終わり方。

use std::borrow::Cow;
use sake_harness::Scratch;
use sake_testkit::linux;
use crate::{Placed, compile, place, shuffled};
use crate::real::{Finish, Tried};

#[test]
fn echo_writes_like_linux() {
    let echo = place(linux::ECHO).unwrap();
    assert_eq!(echo.compare(&["hello", "", "sake  linux", "日本語"], &[]).unwrap().out, "hello  sake  linux 日本語\n");
    assert_eq!(echo.compare(&[], &[]).unwrap().out, "\n");
}

#[test]
fn cat_copies_like_linux() {
    let cat = place(linux::CAT).unwrap();
    let text: Vec<u8> = (0..60_000u32).flat_map(u32::to_le_bytes).collect();
    cat.compare(&[], &text).unwrap();
    cat.compare(&[], &[]).unwrap();
}

#[test]
fn sort_orders_like_linux() {
    let sort = place(linux::SORT).unwrap();
    let lines = shuffled(20_000) + "\n";
    let mut wanted: Vec<&str> = lines.lines().collect();
    wanted.sort_unstable();
    assert_eq!(sort.compare(&[], lines.as_bytes()).unwrap().out, wanted.join("\n") + "\n");
    assert_eq!(sort.compare(&[], b"b\n\nab\na").unwrap().out, "\na\nab\nb\n");
}

#[test]
fn the_first_stack_is_the_one_linux_makes() {
    let stack = place(linux::STACK).unwrap();
    for arguments in [&[][..], &["one"], &["one", "", "three", "とても長い引数"]] {
        assert_eq!(stack.compare(arguments, &[]).unwrap().end, Finish::Exited(0x12C & 0xFF));
    }
}

/// 失敗を一つずつ起こして照合する。`stack_runs` は、スタックの上の命令を実行できる印の無い実行ファイル。
fn compare_faults(exe: &'static [u8], stack_runs: bool) -> Tried<()> {
    let faults = [
        ("read-null", Some(11)), ("write-constant", Some(11)), ("run-stack", Some(11)), ("divide", Some(8)), ("divide-overflow", Some(8)), ("undefined", Some(4)),
        ("breakpoint", Some(5)), ("int-3", Some(5)), ("int-4", Some(11)), ("int-81", Some(11)), ("halt", Some(11)), ("float-divide", Some(8)),
        ("deep", None), ("endless", Some(11)), ("far-below-stack", None), ("beyond-stack-limit", Some(11)), ("call-into-growth", None), ("exit", None), ("nothing", None),
    ];
    let guest = place(exe)?;
    for (name, signal) in faults {
        let signal = signal.filter(|_| !stack_runs || name != "run-stack");
        let end = guest.compare(&[name], &[])?.end;
        assert_eq!(signal.is_some(), end == Finish::Signaled(signal.unwrap_or(0)), "{name}: {end:?}");
    }
    Ok(())
}

#[test]
fn faults_end_with_the_same_signal_as_linux() {
    compare_faults(linux::FAULT, false).unwrap();
}

#[test]
fn faults_of_unmarked_programs_end_with_the_same_signal_as_linux() {
    compare_faults(linux::FAULT_UNMARKED, true).unwrap();
}

#[test]
fn transfers_fail_and_stop_where_linux_does() {
    let transfer = place(linux::TRANSFER).unwrap();
    let input: Vec<u8> = (0..20_000u32).flat_map(|n| (n * 31).to_le_bytes()).take(50_000).collect();
    for name in [
        "write-over-end", "write-short-over-end", "write-nowhere", "write-nothing-nowhere", "write-input", "write-closed",
        "writev", "writev-over-end", "writev-none", "writev-many", "writev-negative-count", "writev-negative-len", "writev-nowhere", "writev-closed",
        "readv-output", "readv", "read-over-end", "read-short-over-end", "read-nowhere", "read-nothing-nowhere", "read-output", "read-to-end",
    ] {
        transfer.compare(&[name], &input).unwrap();
    }
}

/// 標準ライブラリと musl の上の普通のコマンド (並べ替え・浮動小数点の書式・捕まえた panic) が、Linux と同じ出力で終わる。
#[test]
fn a_command_on_a_real_runtime_runs_like_linux() {
    let command = compile("runtime").unwrap();
    let lines = shuffled(2_000);
    let seen = command.compare(&["one", "", "とても長い引数"], lines.as_bytes()).unwrap();
    assert_eq!((seen.end, seen.out.ends_with("捕まえた true\n")), (Finish::Exited(7), true), "{}", seen.out);
    assert_eq!(command.compare(&[], b"b\n\na").unwrap().end, Finish::Exited(7));
}

/// 一つの CPU の、動的リンカの試験のゲスト。
pub(super) struct Guests {
    pub loader: &'static [u8],
    /// PT_INTERP に場所取りを持つ実行ファイル。
    pub dynamic: &'static [u8],
    /// 同じもので動的リンカを使わないもの。
    pub still: &'static [u8],
}

/// 動的リンカを持つ実行ファイルと、execve で試すファイルを置いた所。
pub(super) struct Dynamic {
    /// 動かす実行ファイル。
    pub placed: Placed,
    /// 動的リンカを持つ別の実行ファイル。
    pub good: String,
    pub still: String,
    /// 動的リンカが無い (ENOENT)、ディレクトリ (EACCES)、ELF でない (ELIBBAD) 実行ファイル。
    pub missing: String,
    pub directory: String,
    pub unreadable: String,
}

impl Dynamic {
    pub(super) fn place(guests: &Guests) -> Tried<Dynamic> {
        use std::os::unix::fs::PermissionsExt as _;
        let scratch = Scratch::new("linux")?;
        let name = |file: &str| scratch.path().join(file).to_str().map(str::to_owned).ok_or("一時ディレクトリの名前が UTF-8 でない");
        let mut libraries = Vec::new();
        let mut put = |file: &str, contents: Vec<u8>| -> Tried<String> {
            let path = name(file)?;
            std::fs::write(&path, &contents)?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
            libraries.push((path.clone(), contents));
            Ok(path)
        };
        let interpreted = |loader: &str| linux::interpreted(guests.dynamic, loader).ok_or("動的リンカの名前が場所取りに入らない");
        let loader = put("loader", guests.loader.to_vec())?;
        let text = put("text", b"not an ELF file, but long enough to be read as a header of one.......".to_vec())?;
        let program = interpreted(&loader)?;
        let good = put("good", program.clone())?;
        let missing = put("missing", interpreted(&name("nothing")?)?)?;
        let directory = put("directory", interpreted(scratch.path().to_str().ok_or("一時ディレクトリの名前が UTF-8 でない")?)?)?;
        let unreadable = put("unreadable", interpreted(&text)?)?;
        let still = put("still", guests.still.to_vec())?;
        let path = put("guest", program.clone())?;
        libraries.retain(|(at, _)| *at != path);
        let placed = Placed { path, exe: Cow::Owned(program), libraries, _scratch: scratch };
        Ok(Dynamic { placed, good, still, missing, directory, unreadable })
    }
}

#[test]
fn dynamic_programs_start_like_linux() {
    let dynamic = Dynamic::place(&Guests { loader: linux::LOADER, dynamic: linux::DYNAMIC, still: linux::STATIC_PIE }).unwrap();
    let seen = dynamic.placed.compare(&[], b"").unwrap();
    assert_eq!(seen.end, Finish::Exited(42));
    assert!(seen.out.contains("image 56555000\n"), "{}", seen.out);
    // 断られた理由は順に ENOENT、EACCES、ELIBBAD。最後の引数で入れ替わる。
    for next in [&dynamic.good, &dynamic.still] {
        let seen = dynamic.placed.compare(&[&dynamic.missing, &dynamic.directory, &dynamic.unreadable, next], b"").unwrap();
        assert!(seen.out.starts_with("base ") && seen.out.contains("execve fffffffe\nexecve fffffff3\nexecve ffffffb0\n"), "{}", seen.out);
    }
}

#[test]
fn select_waits_like_linux() {
    let guest = place(linux::CAUGHT).unwrap();
    for scene in ["selected", "selected_signals"] {
        guest.compare(&[scene], &[]).unwrap();
    }
}

#[test]
fn namespaces_look_like_linux() {
    let process = place(linux::PROCESS).unwrap();
    // 特権の利用者がファイルを開くことは、sake が本物の答えを確かめていない使い方として止まる。
    if std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap()) != 0 {
        for scene in ["namespaces", "userns", "uts", "ipcns", "chroot", "setns", "timens", "cgroupns", "pidns", "mounts"] {
            process.compare(&[scene], &[]).unwrap();
        }
    }
}

/// 時刻の名前空間の中の `io_uring` の時刻を指した待ち。2026 年 5 月より前の Linux はずれを引かないので、直した Linux 6.18 の
/// 出力の記録と比べる。
#[test]
fn ring_deadlines_follow_the_time_namespace() {
    const RING: &str = "ring 1\nmapped rings 1\nmapped entries 1\nentered 1\ncompletions 1\ndata 7\nresult -62\nflags 0\nexpired 1\n";
    let process = place(linux::PROCESS).unwrap();
    let (_, identity) = process.native(&["basic"], &[]).unwrap();
    if std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap()) != 0 {
        let wanted = format!("unshare 0\nmonotonic 1000000 0\nboottime 3000000 0\n 39\n{RING}{RING}waited 1\nstatus 0\n");
        let seen = process.sake(sake_core::exec::Reference, identity, &["timens_ring"], &[]).unwrap();
        assert_eq!((seen.end, seen.out), (Finish::Exited(0), wanted));
    }
}
