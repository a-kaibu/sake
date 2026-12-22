//! 本物の Linux との照合: 同じ実行ファイルを、この機械の Linux (番地の無作為化を切った 32 ビットのプロセス) と sake の両方で動かし、
//! 標準出力・標準エラー・終わり方を比べる。sake は参照実行器と翻訳した実行器の両方で動かす。

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::borrow::Cow;
use std::ffi::{CStr, CString};
use std::io::Write as _;
use std::os::unix::process::ExitStatusExt as _;
use std::process::{Command, Stdio};
use std::os::unix::fs::MetadataExt as _;

use proptest::prelude::*;
use kome::Duration;
use sake::host::Clock as _;
use sake::run::{Executor, Reference};
use sake_harness::Scratch;
use sake_host_fake::{Behavior, FakeHost};
use sake_files::Reading;
use sake_files::store::InMemory;
use sake_linux::disk::Disk;
use sake_linux::end::{End, Signal};
use sake_linux::input::Whole;
use sake_linux::run::{Options, run};
use sake_linux::stack::{Contents, Identity};
use sake_testkit::linux;
use sake_wasm::{TargetProfile, dispatch::{Limits, Translator}};
use sake_wasmi::Wasmi;

#[cfg(test)]
mod files;
/// 乱数の場面。
#[cfg(test)]
mod scenes;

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

/// 機械ごとに違う上限を揃える。記述子の数は Linux の既定の 1024。スタックは Linux の既定で sake の値でもある 8 MiB (GitHub の機械は 16 MiB)。
/// コアの上限 1 は、ファイルにもパイプの先の道具にもコアを渡さない、Linux が決めた値 (core(5))。
const LIMITS: [&str; 3] = ["--stack=8388608:", "--core=1:", "--nofile=1024:"];

/// `program` を、どの機械でも同じ条件 (上限・既定のシグナルの処理・無作為化なし・32 ビットの名乗り) で起動する命令。
/// 無視するシグナルは親から引き継ぐので (後ろで動かしたシェルは SIGINT を無視する)、既定に戻す。
fn fixed(program: &str) -> Command {
    let mut command = Command::new("/usr/bin/prlimit");
    command.args(LIMITS).args(["/usr/bin/env", "--default-signal", "/usr/bin/setarch", "i386", "-R", program]);
    command
}

/// 実行ファイルを置いた場所。
struct Placed {
    path: String,
    exe: Cow<'static, [u8]>,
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
    Ok(Placed { path, exe: Cow::Borrowed(exe), _scratch: scratch })
}

/// guest/linux/<名前>.rs を、musl と標準ライブラリを静的に結合した i386 の実行ファイルにして置く。
fn compile(name: &str) -> Tried<Placed> {
    let scratch = Scratch::new("linux")?;
    let path = scratch.path().join("guest");
    let source = format!("{}/../../guest/linux/{name}.rs", env!("CARGO_MANIFEST_DIR"));
    let built = Command::new("rustc")
        .args(["--edition=2024", "-Copt-level=2", "-Clinker=rust-lld", "-Ctarget-feature=+crt-static", "-Crelocation-model=static", "--target=i686-unknown-linux-musl", "-o"])
        .arg(&path)
        .arg(source)
        .output()?;
    if !built.status.success() {
        return Err(String::from_utf8_lossy(&built.stderr).into());
    }
    let exe = Cow::Owned(std::fs::read(&path)?);
    let path = path.to_str().ok_or("一時ディレクトリの名前が UTF-8 でない")?.to_owned();
    Ok(Placed { path, exe, _scratch: scratch })
}

/// 照合に使う /dev/shm の、読んだ時刻の残し方。
#[cfg(test)]
fn reading() -> Tried<Reading> {
    let mounts = std::fs::read_to_string("/proc/self/mounts")?;
    // (後の行ほど新しく付けたもので、上に重なる)
    let options = mounts.lines().rev().map(|line| line.split(' ')).find_map(|mut words| (words.nth(1) == Some("/dev/shm")).then(|| words.nth(1))).flatten();
    let options: Vec<&str> = options.ok_or("/dev/shm が無い")?.split(',').collect();
    if options.contains(&"noatime") {
        return Err("/dev/shm が読んだ時刻を残さない".into());
    }
    Ok(if options.contains(&"relatime") { Reading::Relative } else { Reading::Always })
}

impl Placed {
    /// この機械の Linux で動かした結果と、そのときの識別。
    fn native(&self, arguments: &[&str], input: &[u8]) -> Tried<(Seen, Identity)> {
        let mut command = fixed(&self.path);
        command.args(arguments);
        let own = std::fs::metadata("/proc/self")?;
        Placed::watch(command, (own.uid(), own.gid()), input)
    }

    /// 使う人とグループ `owner` で走る命令 `command` の結果と、そのときの識別。
    fn watch(mut command: Command, owner: (u32, u32), input: &[u8]) -> Tried<(Seen, Identity)> {
        let mut child = command
            .env_clear()
            .envs(ENVIRONMENT)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let identity = Identity { user: owner.0, group: owner.1, process: child.id(), parent: std::process::id() };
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
    fn sake<X: Executor>(&self, executor: X, identity: Identity, arguments: &[&str], input: &[u8]) -> Tried<Seen> {
        self.bounded(executor, identity, arguments, input, STEPS)
    }

    /// sake で、`step_limit` 個までの命令で動かした結果。
    fn bounded<X: Executor>(&self, mut executor: X, identity: Identity, arguments: &[&str], input: &[u8], step_limit: u64) -> Tried<Seen> {
        let path = CString::new(self.path.as_str())?;
        let arguments: Vec<CString> = arguments.iter().map(|text| CString::new(*text)).collect::<Result<_, _>>()?;
        let mut words: Vec<&CStr> = vec![&path];
        words.extend(arguments.iter().map(CString::as_c_str));
        let environment: Vec<CString> = ENVIRONMENT.iter().map(|(name, value)| CString::new(format!("{name}={value}"))).collect::<Result<_, _>>()?;
        let environment: Vec<&CStr> = environment.iter().map(CString::as_c_str).collect();
        let contents = Contents { path: &path, arguments: &words, environment: &environment, identity };
        // この機械の、置ける最も低い番地。
        let lowest = std::fs::read_to_string("/proc/sys/vm/mmap_min_addr")?.trim().parse()?;
        let mut host = FakeHost::new(Behavior { step_cost: Duration::from_nanos(10), ..Behavior::default() });
        let mut disk = Disk::new(identity, 0o700, reading()?, InMemory::new(1 << 28), host.wall()).map_err(|failure| format!("{failure:?}"))?;
        let outcome = run(&mut host, &mut Whole(input), &mut disk, &mut executor, &self.exe, contents, Options { lowest, step_limit, ..Options::default() });
        let end = match outcome.end {
            End::Exited(code) => Finish::Exited(i32::from(code)),
            End::Signaled(signal) => Finish::Signaled(number(signal)),
            other @ (End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_)) => Finish::Other(format!("{other:?}")),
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
        Signal::Pipe => 13,
    }
}

#[test]
fn programs_run_under_the_same_limits_on_every_machine() {
    let limits = fixed("/usr/bin/cat").arg("/proc/self/limits").output().unwrap();
    let limits = String::from_utf8(limits.stdout).unwrap();
    let soft = |name: &str| limits.lines().find_map(|line| line.strip_prefix(name)?.split_whitespace().next());
    assert_eq!((soft("Max stack size"), soft("Max core file size"), soft("Max open files")), (Some("8388608"), Some("1"), Some("1024")));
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

/// 記述子とセグメントレジスタの操作の並び (guest/linux/segment.c)。
fn segment_operations() -> impl Strategy<Value = Vec<[u32; 6]>> {
    let entry = prop_oneof![6 => 12u32..15, 4 => Just(u32::MAX), 1 => prop::sample::select(vec![0, 6, 11, 15, 16, 0x8000_0000])];
    // スレッドの記述子 (12 から 14) は特権 3 で指す。他の特権のセレクタは、記述子を替えたときに Linux が読み直さず、
    // 次にスレッドが切り替わった時に読み直すので、答えが時機で変わる。替えない場合は、下の決まった並びが見る。
    let selector = prop_oneof![8 => prop::sample::select(vec![0x63u32, 0x6B, 0x73]), 3 => Just(0u32), 2 => prop::sample::select(vec![0x2Bu32, 0x28]), 1 => (4u32..0x100).prop_map(|selector| if (12..15).contains(&(selector >> 3)) { selector | 3 } else { selector })];
    // 32 ビット・ページで数える・使える (C のランタイムの旗) を多く、他は旗の全ての組。
    let flags = prop_oneof![8 => Just(0x51u32), 2 => Just(0x11u32), 1 => Just(0x28u32), 1 => Just(0u32), 2 => 0u32..0x100, 1 => any::<u32>()];
    let limit = prop_oneof![8 => Just(0xF_FFFFu32), 1 => Just(0u32), 1 => any::<u32>()];
    let offset = (0u32..32).prop_map(|word| word.wrapping_mul(4));
    let operation = prop_oneof![
        5 => (entry.clone(), offset.clone(), limit, flags).prop_map(|(entry, base, limit, flags)| [0, entry, base, limit, flags, 0]),
        1 => (entry.clone(), prop::sample::select(vec![0x28u32, 0, 0x51, 0xA8])).prop_map(|(entry, flags)| [0, entry, 0, if flags == 0x51 { 0xF_FFFF } else { 0 }, flags, 1]),
        2 => entry.prop_map(|entry| [1, entry, 0, 0, 0, 0]),
        4 => (2u32..4, selector.clone()).prop_map(|(kind, selector)| [kind, selector, 0, 0, 0, 0]),
        1 => (4u32..7, prop_oneof![4 => Just(0x2Bu32), 1 => selector]).prop_map(|(kind, selector)| [kind, selector, 0, 0, 0, 0]),
        3 => (7u32..9, offset.clone()).prop_map(|(kind, offset)| [kind, offset, 0, 0, 0, 0]),
        1 => Just([9u32, 0, 0, 0, 0, 0]),
        1 => (offset.clone(), any::<u32>()).prop_map(|(offset, value)| [10, offset, value, 0, 0, 0]),
        1 => offset.prop_map(|offset| [11, offset, 0, 0, 0, 0]),
        1 => (0u32..2, prop::sample::select(vec![0u32, 0xFFFF_F000])).prop_map(|(which, at)| [12, which, at, 0, 0, 0]),
    ];
    prop::collection::vec(operation, 1..24)
}

/// C のランタイムが始めに使うシステムコールの答え。
#[test]
fn startup_calls_match_linux() {
    assert_eq!(place(linux::STARTUP).unwrap().compare(&[], &[]).unwrap().end, Finish::Exited(0));
}

/// glibc が始めに使うシステムコールの答えが、この機械の Linux の通り。
#[test]
fn runtime_calls_match_linux() {
    assert_eq!(place(linux::RUNTIME).unwrap().compare(&[], &[]).unwrap().end, Finish::Exited(0));
}

/// 書けない並びを rseq へ届けると SIGSEGV で終わる。Linux 6.19 からは EFAULT を返すので、名乗る版と同じ動きの、それより前の Linux でだけ照合する
/// (sake の答えは tests/run.rs がどの機械でも確かめる)。
#[test]
fn an_unwritable_section_ends_like_an_older_linux() {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let version: Vec<u32> = release.split(|c: char| !c.is_ascii_digit()).take(2).map(|part| part.parse().unwrap()).collect();
    if version < vec![6, 19] {
        assert_eq!(place(linux::RUNTIME).unwrap().compare(&["unwritable"], &[]).unwrap().end, Finish::Signaled(11));
    }
}

/// シグナルの設定と poll の操作の並び (guest/linux/signal.c)。
fn signal_operations() -> impl Strategy<Value = Vec<[u32; 10]>> {
    let signal = prop_oneof![6 => prop::sample::select(vec![11u32, 13]), 3 => 0u32..68, 1 => any::<u32>()];
    let place = || prop_oneof![4 => Just(0u32), 6 => 1u32..3, 1 => 3u32..5];
    let len = || prop_oneof![9 => Just(8u32), 1 => prop::sample::select(vec![0u32, 4, 16, u32::MAX])];
    let word = || prop_oneof![3 => 0u32..3, 2 => any::<u32>(), 1 => prop::sample::select(vec![1u32 << 10, 0x0400_0000, 0x1400_0000, 0x1C00_0004, 1 << 31, 1 << 31 | 1, 1 << 31 | 2])];
    let size = prop_oneof![3 => Just(8192u32), 1 => 2040u32..2056, 1 => any::<u32>()];
    let start = prop_oneof![2 => Just(u32::MAX), 1 => any::<u32>(), 1 => Just(0u32)];
    let descriptor = || prop_oneof![6 => 0u32..3, 1 => 3u32..90, 1 => Just(u32::MAX)];
    let events = || prop_oneof![2 => Just(0u32), 2 => Just(1u32), 2 => Just(4u32), 2 => 0u32..0x1_0000];
    let operation = prop_oneof![
        4 => (signal, place(), place(), [word(), word(), word(), word(), word()], len()).prop_map(|(signal, new, old, [a, b, c, d, e], len)| [0, signal, new, old, a, b, c, d, e, len]),
        3 => (prop_oneof![9 => 0u32..3, 1 => any::<u32>()], place(), place(), word(), word(), len()).prop_map(|(how, new, old, low, high, len)| [1, how, new, old, low, high, 0, 0, 0, len]),
        3 => (place(), place(), start, word(), size).prop_map(|(new, old, start, flags, size)| [2, 0, new, old, start, flags, size, 0, 0, 0]),
        3 => (prop_oneof![8 => 0u32..4, 1 => 1023u32..1027, 1 => any::<u32>()], prop_oneof![9 => Just(0u32), 1 => 3u32..5], (descriptor(), events(), descriptor(), events()), 0u32..3)
            .prop_map(|(count, new, (a, b, c, d), timeout)| [3, count, new, 0, a, b, c, d, 0, timeout]),
        1 => Just([4u32, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    ];
    prop::collection::vec(operation, 1..24)
}

/// シグナルの設定の答えと、覚えている中身と、命令の失敗の終わり方が、本物の Linux の通り。
#[test]
fn signal_calls_match_linux() {
    let guest = place(linux::SIGNAL).unwrap();
    proptest!(ProptestConfig::with_cases(400), |(operations in signal_operations())| {
        let input: Vec<u8> = operations.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
        let (wanted, identity) = guest.native(&[], &input).unwrap();
        let seen = guest.sake(Reference, identity, &[], &input).unwrap();
        // ゲストの関数が処理する失敗は、名前を付けて止まる (数え過ぎれば proptest が失敗する)。
        prop_assume!(!matches!(&seen.end, Finish::Other(what) if what.contains("Handler")));
        prop_assert_eq!(seen, wanted);
    });
}

/// SIGINT を無視する親から起動しても、この機械の答えは既定の処理のもの。
#[test]
fn an_ignored_signal_is_not_inherited() {
    let guest = place(linux::SIGNAL).unwrap();
    let operation = [0u32, 2, 0, 1, 0, 0, 0, 0, 0, 8];
    let input = guest.path.clone() + ".input";
    std::fs::write(&input, operation.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let fixed = fixed(&guest.path);
    let output = Command::new("/bin/sh").args(["-c", "trap '' INT; exec \"$@\"", "sh"]).arg(fixed.get_program()).args(fixed.get_args()).stdin(std::fs::File::open(input).unwrap()).output().unwrap();
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "answer 00000000\n".to_owned() + &"word 00000000\n".repeat(5));
}

/// 読み終えた入力は HUP、書く端はいつも書け、負の記述子は見ず、開いていない記述子は NVAL。
#[test]
fn polling_matches_linux() {
    let guest = place(linux::SIGNAL).unwrap();
    for (first, events, timeout) in [(0u32, 1u32, u32::MAX), (1, 4, u32::MAX), (1, 0x100, 0), (2, 0xFFFF, 0), (1, 1, 1), (u32::MAX, 0xFFFF, 1), (9, 0, u32::MAX)] {
        let operation = [3u32, 2, 0, 0, first, events, u32::MAX, 0, 0, timeout];
        let input: Vec<u8> = operation.iter().flat_map(|word| word.to_le_bytes()).collect();
        assert_eq!(guest.compare(&[], &input).unwrap().end, Finish::Exited(0));
    }
}

/// 標準ライブラリと musl の上の普通のコマンド (並べ替え・浮動小数点の書式・捕まえた panic) が、Linux と同じ出力で終わる。
#[test]
fn a_command_on_a_real_runtime_runs_like_linux() {
    let command = compile("runtime").unwrap();
    let lines = (0..2_000u32).map(|n| (n.wrapping_mul(2_654_435_761) % 100_003).to_string()).collect::<Vec<_>>().join("\n");
    let seen = command.compare(&["one", "", "とても長い引数"], lines.as_bytes()).unwrap();
    assert_eq!((seen.end, seen.out.ends_with("捕まえた true\n")), (Finish::Exited(7), true), "{}", seen.out);
    assert_eq!(command.compare(&[], b"b\n\na").unwrap().end, Finish::Exited(7));
}

/// 特権の付いた空のセレクタ (1 から 3) は、カーネルから IRET で戻ると 0 になる。Intel の SDM が決める動きなので、Intel の機械でだけ照合する
/// (sake の答えは tests/run.rs がどの機械でも確かめる)。
#[test]
fn empty_selectors_are_cleared_like_an_intel_cpu() {
    if !std::fs::read_to_string("/proc/cpuinfo").unwrap().contains("GenuineIntel") {
        return;
    }
    let guest = place(linux::SEGMENT).unwrap();
    for empty in 1u32..4 {
        for register in [2u32, 3] {
            let operations = [[register, empty, 0, 0, 0, 0], [1, 12, 0, 0, 0, 0]];
            let input: Vec<u8> = operations.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
            guest.compare(&[], &input).unwrap();
        }
    }
}

/// 記述子の答え、セレクタの値、セグメントを通した読み書きと #GP が、本物の Linux と CPU の通り。
#[test]
fn thread_areas_match_linux() {
    let guest = place(linux::SEGMENT).unwrap();
    // C のランタイムが始めにすること: 空きを選ばせ、GS で指して読む。
    let runtime = [[0, u32::MAX, 8, 0xF_FFFF, 0x51, 0], [3, 0x63, 0, 0, 0, 0], [8, 4, 0, 0, 0, 0], [0, 12, 16, 0xF_FFFF, 0x51, 0], [8, 4, 0, 0, 0, 0], [3, 0x60, 0, 0, 0, 0], [8, 8, 0, 0, 0, 0], [3, 0x63, 0, 0, 0, 0], [0, 12, 0, 0, 0x28, 1]];
    let input: Vec<u8> = runtime.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
    let seen = guest.compare(&[], &input).unwrap();
    let read: Vec<&str> = seen.out.lines().filter(|line| line.starts_with("gs ")).collect();
    assert_eq!(read, ["gs 00001003", "gs 00001005", "gs 00001006"]);
    proptest!(ProptestConfig::with_cases(400), |(operations in segment_operations())| {
        let input: Vec<u8> = operations.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
        let (wanted, identity) = guest.native(&[], &input).unwrap();
        let seen = guest.sake(Reference, identity, &[], &input).unwrap();
        // 番地の全てを同じに読み書きできないセグメントは、扱わないと言って止まる (数え過ぎれば proptest が失敗する)。
        prop_assume!(!matches!(&seen.end, Finish::Other(what) if what.contains("Segment")));
        prop_assert_eq!(&seen, &wanted);
        prop_assert_eq!(&guest.sake(jit().unwrap(), identity, &[], &input).unwrap(), &wanted);
    });
}
