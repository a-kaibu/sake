//! 本物の Linux との照合: 同じ実行ファイルを、この機械の Linux (番地の無作為化を切った 32 ビットのプロセス) と sake の両方で動かし、
//! 標準出力・標準エラー・終わり方を比べる。sake は参照実行器と翻訳した実行器の両方で動かす。

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::ffi::{CStr, CString};
use std::io::Write as _;
use std::os::unix::process::ExitStatusExt as _;
use std::process::{Command, Stdio};
use std::os::unix::fs::MetadataExt as _;

use proptest::prelude::*;
use sake::run::{Executor, Reference};
use sake_harness::Scratch;
use sake_host_fake::{Behavior, FakeHost};
use sake_linux::end::{End, Signal};
use sake_linux::input::Whole;
use sake_linux::run::{Options, run};
use sake_linux::stack::{Contents, Identity};
use sake_testkit::linux;
use sake_wasm::{TargetProfile, dispatch::{Limits, Translator}};
use sake_wasmi::Wasmi;

/// 試験の道具の結果 (失敗は試験が見せる)。
type Tried<T> = Result<T, Box<dyn std::error::Error>>;

/// 両方で比べるもの。
#[derive(Debug, PartialEq, Eq)]
struct Seen {
    end: Finish,
    out: String,
    err: Vec<u8>,
}

/// 終わり方。
#[derive(Debug, PartialEq, Eq)]
enum Finish {
    Exited(i32),
    Signaled(i32),
    Other(String),
}

/// 命令の数の上限。終わらないゲストを、試験の時間切れより先に、上限で止まったと分かる形で落とす。
const STEPS: u64 = 50_000_000;

/// 環境。
const ENVIRONMENT: [(&str, &str); 2] = [("LANG", "C"), ("LONG", "とても長い値 0123456789 0123456789 0123456789")];

/// 機械ごとに違う上限を揃える。スタックは Linux の既定で sake の値でもある 8 MiB (GitHub の機械は 16 MiB)。
/// コアの上限 1 は、ファイルにもパイプの先の道具にもコアを渡さない、Linux が決めた値 (core(5))。
const LIMITS: [&str; 2] = ["--stack=8388608:", "--core=1:"];

/// `program` を、どの機械でも同じ条件 (上限・無作為化なし・32 ビットの名乗り) で起動する命令。
fn fixed(program: &str) -> Command {
    let mut command = Command::new("/usr/bin/prlimit");
    command.args(LIMITS).args(["/usr/bin/setarch", "i386", "-R", program]);
    command
}

/// 実行ファイルを置いた場所。
struct Placed {
    path: String,
    exe: &'static [u8],
    _scratch: Scratch,
}

/// `exe` を、この機械で動かせるように置く。
fn place(exe: &'static [u8]) -> Tried<Placed> {
    use std::os::unix::fs::PermissionsExt as _;
    let scratch = Scratch::new("linux")?;
    let path = scratch.path().join("guest");
    std::fs::write(&path, exe)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    let path = path.to_str().ok_or("一時ディレクトリの名前が UTF-8 でない")?.to_owned();
    Ok(Placed { path, exe, _scratch: scratch })
}

impl Placed {
    /// この機械の Linux で動かした結果と、そのときの識別。
    fn native(&self, arguments: &[&str], input: &[u8]) -> Tried<(Seen, Identity)> {
        let mut child = fixed(&self.path)
            .args(arguments)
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
            scope.spawn(move || drop(stdin.write_all(input)));
            child.wait_with_output()
        })?;
        let end = match (output.status.code(), output.status.signal()) {
            (Some(code), _) => Finish::Exited(code),
            (None, Some(signal)) => Finish::Signaled(signal),
            (None, None) => Finish::Other(output.status.to_string()),
        };
        Ok((Seen { end, out: String::from_utf8_lossy(&output.stdout).into_owned(), err: output.stderr }, identity))
    }

    /// sake で動かした結果。
    fn sake<X: Executor>(&self, mut executor: X, identity: Identity, arguments: &[&str], input: &[u8]) -> Tried<Seen> {
        let path = CString::new(self.path.as_str())?;
        let arguments: Vec<CString> = arguments.iter().map(|text| CString::new(*text)).collect::<Result<_, _>>()?;
        let mut words: Vec<&CStr> = vec![&path];
        words.extend(arguments.iter().map(CString::as_c_str));
        let environment: Vec<CString> = ENVIRONMENT.iter().map(|(name, value)| CString::new(format!("{name}={value}"))).collect::<Result<_, _>>()?;
        let environment: Vec<&CStr> = environment.iter().map(CString::as_c_str).collect();
        let contents = Contents { path: &path, arguments: &words, environment: &environment, identity, random: [7; 16] };
        // この機械の、置ける最も低い番地。
        let lowest = std::fs::read_to_string("/proc/sys/vm/mmap_min_addr")?.trim().parse()?;
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, &mut Whole(input), &mut executor, self.exe, contents, Options { lowest, step_limit: STEPS, ..Options::default() });
        let end = match outcome.end {
            End::Exited(code) => Finish::Exited(i32::from(code)),
            End::Signaled(signal) => Finish::Signaled(number(signal)),
            other @ (End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::StepLimit | End::Halted | End::Limit(_) | End::Host(_) | End::Broken(_)) => Finish::Other(format!("{other:?}")),
        };
        Ok(Seen { end, out: String::from_utf8_lossy(host.stdout()).into_owned(), err: host.stderr().to_vec() })
    }

    /// 三つの結果が同じことを確かめ、その結果を返す。
    fn compare(&self, arguments: &[&str], input: &[u8]) -> Tried<Seen> {
        let (wanted, identity) = self.native(arguments, input)?;
        assert_eq!(self.sake(Reference, identity, arguments, input)?, wanted, "参照実行器 {arguments:?}");
        assert_eq!(self.sake(jit()?, identity, arguments, input)?, wanted, "翻訳した実行器 {arguments:?}");
        Ok(wanted)
    }
}

/// 翻訳した実行器。
fn jit() -> Tried<sake_runner::Jit> {
    let wasmi = Wasmi::new().map_err(|failure| format!("{failure:?}"))?;
    Ok(sake_jit::Jit(Translator::new(wasmi, TargetProfile::OPTIMIZING, Limits::DEFAULT)))
}

/// Linux のシグナルの番号。
const fn number(signal: Signal) -> i32 {
    match signal {
        Signal::IllegalInstruction => 4,
        Signal::Trap => 5,
        Signal::FloatingPoint => 8,
        Signal::Segmentation => 11,
    }
}

#[test]
fn programs_run_under_the_same_limits_on_every_machine() {
    let limits = fixed("/usr/bin/cat").arg("/proc/self/limits").output().unwrap();
    let limits = String::from_utf8(limits.stdout).unwrap();
    let soft = |name: &str| limits.lines().find_map(|line| line.strip_prefix(name)?.split_whitespace().next());
    assert_eq!((soft("Max stack size"), soft("Max core file size")), (Some("8388608"), Some("1")));
}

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
    let lines = (0..20_000u32).map(|n| (n.wrapping_mul(2_654_435_761) % 100_003).to_string()).collect::<Vec<_>>().join("\n") + "\n";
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

/// `base` から `count` ページ上。
const fn page_after(base: u32, count: u32) -> u32 {
    base.saturating_add(count.saturating_mul(sake::guest::PAGE))
}

/// `base` から `count` ページ下。
const fn page_before(base: u32, count: u32) -> u32 {
    base.saturating_sub(count.saturating_mul(sake::guest::PAGE))
}

/// ゲストの実行ファイルが置かれる番地 (guest/linux のリンクの既定) と、memory.c の実行ファイルの終わり。
const IMAGE: u32 = 0x0040_0000;
const IMAGE_END: u32 = page_after(IMAGE, 3);

/// `at` から `len` バイトの固定の対応づけ (MAP_FIXED) が、ゲスト自身を置き換えるか。置き換えたゲストは残りの操作を行わず、
/// 0 のページや操作の並びそのものを命令として実行する (数 GiB の 0 なら終わらない)。その動きは `a_guest_that_maps_zeros_over_itself_ends_like_linux` が見る。
const fn replaces_guest(at: u32, len: u32, flags: u32) -> bool {
    flags & 0x10 != 0 && at < IMAGE_END && at.saturating_add(len) > IMAGE
}

/// メモリの操作の並び (guest/linux/memory.c)。番地は、互いに重なりやすい所を選ぶ。
fn operations() -> impl Strategy<Value = Vec<[u32; 6]>> {
    let address = prop_oneof![
        6 => (0u32..24).prop_map(|page| page_after(0x5000_0000, page)),
        4 => (1u32..40).prop_map(|page| page_before(0xF7FF_E000, page)),
        1 => Just(0u32),
        1 => prop::sample::select(vec![0x1000, 0xF000, 0x1_0000, 0x5000_0123, 0xFFFF_D000, 0xFFFF_E000, 0xFFFF_F000, IMAGE, page_after(IMAGE, 1), page_after(IMAGE, 2), 0xFFFF_FFFF]),
        1 => (0u32..64).prop_map(|page| page_before(0xFFFF_E000, page)),
    ];
    let len = prop_oneof![6 => 1u32..0x6000, 4 => (1u32..8).prop_map(|page| page_after(0, page)), 1 => Just(0u32), 1 => prop::sample::select(vec![0x7000_0000, 0xE000_0000, 0xFFFF_E000, 0xFFFF_F001, u32::MAX])];
    // 実行だけの権限 (4) は、保護キー (PKU) のある CPU の Linux だけが本当に読めなくする。sake の CPU に PKU は無い。
    let bits = prop_oneof![8 => 0u32..8, 1 => 8u32..32].prop_map(|bits| if bits & 7 == 4 { bits | 1 } else { bits });
    let flags = prop_oneof![
        6 => Just(0x22u32),
        2 => Just(0x21u32),
        4 => Just(0x32u32),
        3 => Just(0x10_0022u32),
        1 => prop::sample::select(vec![0x20, 0x23, 0x2F, 0x30, 0x2, 0x1, 0x12, 0x4022, 0x8022, 0x2_0022]),
    ];
    let file = prop_oneof![6 => Just(u32::MAX), 1 => 0u32..4];
    let operation = prop_oneof![
        5 => (address.clone(), len.clone(), bits.clone(), flags, file).prop_map(|(at, len, bits, flags, file)| {
            // パイプの、実行できる対応づけと MAP_SHARED_VALIDATE は、Linux の版で答えが違う (sake は扱わない使い方として止める)。
            let anonymous = flags & 0x20 != 0;
            let flags = if !anonymous && flags & 0xF == 3 { flags & !1 } else { flags };
            let flags = if replaces_guest(at, len, flags) { flags & !0x10 } else { flags };
            [0, at, len, if anonymous { bits } else { bits & !4 }, flags, file]
        }),
        3 => (address.clone(), len.clone()).prop_map(|(at, len)| [1, at & !0xFFF | at & 0x100, len, 0, 0, 0]),
        3 => (address.clone(), len, bits).prop_map(|(at, len, bits)| [2, at, len, bits, 0, 0]),
        2 => prop_oneof![9 => 0u32..0x8000, 1 => any::<u32>()].prop_map(|by| [3, by, 0, 0, 0, 0]),
        3 => address.clone().prop_map(|at| [4, at, 0, 0, 0, 0]),
        // 書けるかは uname の答えを書かせて見る。その中身 (Linux の版) は機械ごとに違うので、ゲスト自身の文字列と命令には書かせず、読めるかを見る。
        3 => address.prop_map(|at| [if (IMAGE..IMAGE_END).contains(&at) { 4 } else { 5 }, at, 0, 0, 0, 0]),
    ];
    prop::collection::vec(operation, 1..64)
}

#[test]
fn memory_calls_match_linux() {
    let guests = [place(linux::MEMORY).unwrap(), place(linux::MEMORY_UNMARKED).unwrap()];
    proptest!(ProptestConfig::with_cases(300), |(operations in operations(), which in 0usize..2)| {
        let input: Vec<u8> = operations.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
        let (wanted, identity) = guests[which].native(&[], &input).unwrap();
        let seen = guests[which].sake(Reference, identity, &[], &input).unwrap();
        prop_assert_eq!(seen, wanted);
    });
}

#[test]
fn a_guest_that_maps_zeros_over_itself_ends_like_linux() {
    let whole = [0, IMAGE, IMAGE_END - IMAGE + sake::guest::PAGE, 7, 0x32, u32::MAX];
    let input: Vec<u8> = whole.iter().flat_map(|word| word.to_le_bytes()).collect();
    for exe in [linux::MEMORY, linux::MEMORY_UNMARKED] {
        assert_eq!(place(exe).unwrap().compare(&[], &input).unwrap().end, Finish::Signaled(11));
    }
}
