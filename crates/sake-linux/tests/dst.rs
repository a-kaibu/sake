//! Linux のゲストの決定的シミュレーション試験 (docs/dst.md): 種で決めた世界 (sake-dst-unix) で、i386 と Arm64 の実行ファイルを
//! 動かす。ゲストを足すには、`guests!` に一行書く。

use sake_core::host::Clock;
use sake_core::exec::Reference;
use sake_dst_unix::{Faulty, Invariance, Plan, Ran, agree, explore};
use sake_files::Reading;
use sake_files::store::InMemory;
use sake_jit::WideJit;
use sake_linux::disk::{Disk, Executable};
use sake_linux::end::End;
use sake_linux_core::futex::Order;
use sake_linux::machine::{Arm64, I386, Machine};
use sake_linux::run::{Options, Processes, Progress, spaces};
use sake_linux::stack::{Contents, Identity};
use sake_process::abort::Abort;
use sake_testkit::linux;
use sake_wasm::dispatch::Limits;
use sake_wasm::wide::dispatch::{Profile, WideTranslator};
use sake_wasmi::wide::Wasmi;

/// PR で確かめる種の数。毎朝の CI は環境変数 `SAKE_DST_SEEDS` で増やす。
const SEEDS: u64 = 6;
/// 一つの実行の命令の数の上限。失敗の後で終わらなくなるゲストも、ここで終わる。
const STEP_LIMIT: u64 = 20_000_000;
/// 一つの実行で順番を替える回数の目安の上限。区切りは、失敗の無い世界の命令の数をこれで割った数より細かくしない
/// (数百万命令のゲストを一命令ごとに替えると、一回の実行に十秒を超える)。短いゲストは一命令ごとになる。
const TURNS: u64 = 20_000;
const IDENTITY: Identity = Identity { user: 1000, group: 1000, process: 2, parent: 1, process_group: 1, session: 1 };

/// 動かすゲスト。
#[derive(Clone, Copy)]
struct Subject {
    exe: &'static [u8],
    /// 0 番目の後の引数。
    arguments: &'static [&'static std::ffi::CStr],
    input: &'static [u8],
}

type Seen = Ran<End, Disk<Faulty<InMemory>>>;

/// `finest` は、順番の区切りと kome の区切りの、最も細かい命令の数。
fn run<M: Machine>(subject: Subject, plan: &Plan, finest: u64, mut machine: M) -> Result<Seen, String> {
    let plan = &Plan { slice: plan.slice.map(|slice| slice.max(finest)), quantum: plan.quantum.map(|quantum| quantum.max(finest)), ..plan.clone() };
    let mut host = plan.host();
    let (store, arm) = plan.files();
    let program = Executable { name: c"guest", contents: subject.exe };
    let mut disk = Disk::new(IDENTITY, 0o755, Reading::Relative, store, plan.wall, program).map_err(|error| format!("始めのファイルを置けない: {error:?}"))?;
    arm.arm();
    let mut input = plan.feed(subject.input);
    let arguments: Vec<&std::ffi::CStr> = std::iter::once(c"guest").chain(subject.arguments.iter().copied()).collect();
    let contents = Contents { path: c"guest", arguments: &arguments, environment: &[], identity: IDENTITY };
    let defaults = Options::default();
    let options = Options { step_limit: STEP_LIMIT, limits: plan.limits(defaults.limits), slice: plan.slice.unwrap_or(defaults.slice), yields: true, order: plan.wake.map_or(Order::Arrival, Order::Shuffled), turns: plan.wake.map_or(Order::Arrival, |seed| Order::Shuffled(seed.rotate_left(32))), ..defaults };
    let (end, steps) = match spaces(&mut host, machine.begin(), options.limits) {
        Err(end) => (end, 0),
        Ok(mut kernel) => match Processes::load(&mut kernel, &mut host, &mut input, &mut disk, machine, contents, options) {
            Err(end) => (end, 0),
            Ok(mut processes) => {
                let end = loop {
                    match processes.advance(&mut kernel, &mut host, &mut input, &mut disk, options) {
                        // (入力を待つ間は、呼ぶ側に戻る。続けて呼べば、届いた所から進む)
                        Ok(Progress::Ran | Progress::Waiting) => {}
                        Ok(Progress::Dozing(until)) => host.sleep_until(until),
                        Ok(Progress::Over(end)) | Err(end) => break end,
                    }
                };
                (end, processes.steps())
            }
        },
    };
    let broken = matches!(end, End::Aborted(Abort::Broken(_)));
    let (now, out, err) = host.seen();
    Ok(Ran { end, broken, steps, now, out, err, files: disk })
}

/// `subject` が、失敗の無い世界で最後まで動き、種の世界で性質を守るか。
fn holds<M: Machine>(subject: Subject, invariance: Invariance, machine: impl Fn() -> M) -> Result<(), String> {
    let base = run(subject, &Plan::default(), 1, machine())?;
    if !matches!(base.end, End::Exited(_) | End::Signaled(_)) {
        return Err(format!("失敗の無い世界で最後まで動かない: {:?}", base.end));
    }
    let finest = base.steps.div_ceil(TURNS).max(1);
    explore(sake_dst::seeds(SEEDS)?, invariance, |plan| run(subject, plan, finest, machine())).map_err(|failure| format!("SAKE_DST_SEED={} で再現: {failure}", failure.seed))
}

fn i386(subject: Subject, invariance: Invariance) -> Result<(), String> {
    holds(subject, invariance, || I386::new(Box::leak(Box::new(Reference))))
}

fn arm64(subject: Subject, invariance: Invariance) -> Result<(), String> {
    holds(subject, invariance, || Arm64::new(Box::leak(Box::new(Reference))))
}

/// 同じ世界で、翻訳した実行は参照実行器と同じ終わり方・命令の数・外から見えるものになる。
fn translated(subject: Subject) -> Result<(), String> {
    let reference = |plan: &Plan, finest: u64| run(subject, plan, finest, Arm64::new(&mut Reference));
    let base = reference(&Plan::default(), 1)?;
    let finest = base.steps.div_ceil(TURNS).max(1);
    agree(sake_dst::seeds(SEEDS)?, |plan| reference(plan, finest), |plan| {
        let mut jit = WideJit(WideTranslator::new(Wasmi::<sake_ssa::arm64::Arm64>::new().map_err(|failure| format!("{failure:?}"))?, Profile { translate_after: 0, batch_after: 0, ..Profile::OPTIMIZING }, Limits::DEFAULT));
        run(subject, plan, finest, Arm64::new(&mut jit))
    })
    .map_err(|failure| format!("SAKE_DST_SEED={} で再現: {failure}", failure.seed))
}

/// 標準入力だけを使うゲスト。
const fn fed(exe: &'static [u8], input: &'static [u8]) -> Subject {
    Subject { exe, arguments: &[], input }
}

/// 引数の名前の場面を動かすゲスト。
const fn scene(exe: &'static [u8], arguments: &'static [&'static std::ffi::CStr]) -> Subject {
    Subject { exe, arguments, input: b"" }
}

const LINES: &[u8] = b"banana\napple\ncherry\nbanana\n";

/// ゲストごとに一つの試験にする (並べて走らせ、落ちたゲストだけを走らせ直す)。
macro_rules! guests {
    ($($name:ident: $machine:ident($subject:expr, $invariance:ident)),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                assert_eq!($machine($subject, Invariance::$invariance), Ok(()));
            }
        )*
    };
}

guests!(
    echo: i386(scene(linux::ECHO, &[c"a", c"b"]), Schedule),
    cat: i386(fed(linux::CAT, LINES), Schedule),
    sort: i386(fed(linux::SORT, LINES), Schedule),
    stack: i386(scene(linux::STACK, &[c"one"]), None),
    startup: i386(scene(linux::STARTUP, &[]), None),
    runtime: i386(scene(linux::RUNTIME, &[]), None),
    signal: i386(scene(linux::SIGNAL, &[]), None),
    futex: i386(scene(linux::CAUGHT, &[c"futex"]), Schedule),
    threads: i386(scene(linux::CAUGHT, &[c"threads"]), Schedule),
    thread_signals: i386(scene(linux::CAUGHT, &[c"thread_signals"]), Schedule),
    thread_ends: i386(scene(linux::CAUGHT, &[c"thread_ends"]), Schedule),
    counters: i386(scene(linux::CAUGHT, &[c"counters"]), Schedule),
    basic: i386(scene(linux::PROCESS, &[c"basic"]), Schedule),
    memory: i386(scene(linux::PROCESS, &[c"memory"]), Schedule),
    files: i386(scene(linux::PROCESS, &[c"files"]), Schedule),
    many: i386(scene(linux::PROCESS, &[c"many"]), None),
    piped: i386(scene(linux::PROCESS, &[c"piped"]), Schedule),
    broken: i386(scene(linux::PROCESS, &[c"broken"]), None),
    sleepers: i386(scene(linux::PROCESS, &[c"sleepers"]), None),
    exec: i386(scene(linux::PROCESS, &[c"exec", c"guest", c"executed"]), Schedule),
    clones: i386(scene(linux::PROCESS, &[c"clones"]), None),
    waits: i386(scene(linux::PROCESS, &[c"waits"]), None),
    sockets: i386(scene(linux::PROCESS, &[c"sockets"]), None),
    pairs: i386(scene(linux::PROCESS, &[c"pairs"]), None),
    messages: i386(scene(linux::PROCESS, &[c"messages"]), None),
    datagrams: i386(scene(linux::PROCESS, &[c"datagrams"]), None),
    stops: i386(scene(linux::PROCESS, &[c"stops"]), None),
    interrupted: i386(scene(linux::CAUGHT, &[c"interrupted"]), None),
    nested: i386(scene(linux::CAUGHT, &[c"nested"]), None),
    arm64_echo: arm64(scene(linux::arm64::ECHO, &[c"a", c"b"]), Schedule),
    arm64_cat: arm64(fed(linux::arm64::CAT, LINES), Schedule),
    arm64_sort: arm64(fed(linux::arm64::SORT, LINES), Schedule),
    arm64_basic: arm64(scene(linux::arm64::PROCESS, &[c"basic"]), Schedule),
    arm64_piped: arm64(scene(linux::arm64::PROCESS, &[c"piped"]), Schedule),
    arm64_stack: arm64(scene(linux::arm64::STACK, &[c"one"]), None),
    arm64_startup: arm64(scene(linux::arm64::STARTUP, &[]), None),
    arm64_runtime: arm64(scene(linux::arm64::RUNTIME, &[]), None),
    arm64_signal: arm64(scene(linux::arm64::SIGNAL, &[]), None),
);

/// ゲストごとに一つの、翻訳した実行の試験にする。
macro_rules! translated_guests {
    ($($name:ident: $subject:expr),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                assert_eq!(translated($subject), Ok(()));
            }
        )*
    };
}

translated_guests!(
    translated_arm64_cat: fed(linux::arm64::CAT, LINES),
    translated_arm64_sort: fed(linux::arm64::SORT, LINES),
    translated_arm64_piped: scene(linux::arm64::PROCESS, &[c"piped"]),
    translated_arm64_runtime: scene(linux::arm64::RUNTIME, &[]),
    translated_arm64_signal: scene(linux::arm64::SIGNAL, &[]),
);
