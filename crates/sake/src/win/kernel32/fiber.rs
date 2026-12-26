//! ファイバー (kernel32 の `ConvertThreadToFiber`・`CreateFiber`・`SwitchToFiber` など): 一つのスレッドの上で、スタックと
//! レジスタの組を切り替えて動かす。
//!
//! 切り替えで替わるのは、レジスタ、スタックの範囲と例外の登録 (スレッド環境の欄)、FLS の欄と、互換層がゲストの関数を呼んで
//! いる途中の続き。最後のエラーと TLS はスレッドに残る。測った決まりは docs/measured/kernel32.md のファイバーの章。

use sake_kernel32_core::thread::fls::Turn;
use sake_save::Save;
use crate::win::leaf::Requests;
use crate::win::args::{DataLength, Flags};
use sake_ordered::BTreeMap;

use kome::ThreadId;
use sake_cpu::{Cpu, Reg, exec::MemFault};

use crate::end::{End, Touch};
use crate::guest::Va;
use crate::pe::StackSizes;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::callback::{FlsDone, Saved};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::env::abi::{self, Guest};
use crate::win::error::WinError;
use crate::win::fault::violation;
use crate::win::kernel32::vm::Origin;
use crate::win::kernel32::{Kernel32, fls, heap, needs};
use crate::win::stack::{Asked, reservation};
use crate::win::{Env, Frame, GATE_FIRST, NO_HANDLER, Reply, TEB_EXCEPTION_LIST, TEB_STACK_BASE, TEB_STACK_LIMIT, Windows, state};

/// ファイバーの関数。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "ConvertThreadToFiber", convert_thread_to_fiber),
    api!(Kernel32, "ConvertThreadToFiberEx", convert_thread_to_fiber_ex),
    api!(Kernel32, "ConvertFiberToThread", convert_fiber_to_thread),
    api!(Kernel32, "CreateFiber", create_fiber),
    api!(Kernel32, "CreateFiberEx", create_fiber_ex),
    api!(Kernel32, "DeleteFiber", delete_fiber),
    api!(Kernel32, "SwitchToFiber", switch_to_fiber),
    api!(Kernel32, "IsThreadAFiber", is_thread_a_fiber),
];

/// スレッド環境の、今のファイバー (NT_TIB の FiberData) の場所。
pub(in crate::win) const TEB_FIBER: u32 = 0x10;
/// ファイバーでないスレッドのその欄の値 (NT_TIB の Version)。
pub(in crate::win) const NOT_A_FIBER: u32 = 0x1E00;

/// FIBER_FLAG_FLOAT_SWITCH: x87 と SSE の制御の値もファイバーごとに持つ。
const FLOAT_SWITCH: u32 = 1;
/// ファイバーの記録としてゲストに渡すブロックの大きさ。ゲストが読み書きしてよいのは先頭の引数だけ。
const RECORD: u32 = 0x40;
/// 切り替えが今のファイバーの記録に最初に書く欄の位置。ファイバーでないスレッドは、スレッド環境の欄の値にこれを足した番地への書き込みで違反する。
const SAVED_FIRST: u32 = 0xB8;

/// 新しいファイバーの始めの制御の値 (x87 は 53 ビットの精度、SSE は全ての例外を隠す)。
const FRESH_FLOATS: Floats = Floats { x87: 0x27F, sse: 0x1F80 };

/// スレッド環境の、ファイバーごとに替わる欄の値。
#[derive(Clone, Copy, Debug)]
struct StackWords {
    /// 例外の登録の連なりの先頭。
    chain: u32,
    top: u32,
    limit: u32,
    /// 今のファイバーの欄。
    fiber: u32,
}

/// ファイバーのスタック。
#[derive(Clone, Copy, Debug, Save)]
struct Stack {
    /// 確保の先頭 (放すときに使う)。
    #[save(1)]
    allocation: Va,
    /// スレッド環境の StackBase (上の端)。
    #[save(2)]
    top: u32,
    /// スレッド環境の StackLimit (下の端)。
    #[save(3)]
    limit: u32,
}

/// x87 の制御の語と MXCSR。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Floats {
    #[save(1)]
    x87: u16,
    #[save(2)]
    sse: u16,
}

/// 眠っているファイバーの、続けるのに要るもの。
#[derive(Debug, Save)]
struct Asleep {
    /// SwitchToFiber から戻った所の CPU の状態 (x87 と SSE の部分は使わない)。
    #[save(1)]
    cpu: Cpu,
    /// 例外の登録の連なりの先頭。
    #[save(2)]
    chain: u32,
    #[save(3)]
    stack: Stack,
    /// 呼び出し中のゲストの手続き。
    #[save(4)]
    callbacks: Vec<Saved>,
}

/// ファイバーがどこにいるか。
#[derive(Debug, Save)]
enum Place {
    /// このスレッドの上で動いている。
    #[save(1)]
    Running(#[save(1)] ThreadId),
    /// 作ってから一度も動いていない。始める関数とその引数、スタック。
    #[save(2)]
    Fresh { #[save(1)] start: u32, #[save(2)] parameter: u32, #[save(3)] stack: Stack },
    /// 切り替えて離れた。
    #[save(3)]
    Asleep(#[save(1)] Box<Asleep>),
    /// 動いていたスレッドが終わった (スタックは無い)。
    #[save(4)]
    Ended,
}

/// 渡された番地のファイバーが、呼んだスレッドから見てどうあるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    /// 呼んだスレッドの今のファイバー。
    Current,
    /// 眠っているか、まだ動いていない。
    Ready,
    /// 他のスレッドの上で動いている。
    Elsewhere,
    /// 動いていたスレッドが終わった。
    Ended,
}

/// ファイバーを渡された関数のすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// 続けるか、消す。
    Go,
    /// 今のファイバー自身 (切り替えは何もせず、消せばスレッドが終わる)。
    Myself,
    /// Windows で測っていないので止める。
    Refuse,
}

impl Place {
    /// スレッド `thread` から見たファイバーの様子。
    ///
    /// # 契約
    /// - 後: 動いているなら `thread` の上か他のスレッドの上か、動いていないなら続けられるか終わったか @test(sake::guests fiber::the_default_host_matches_windows)
    fn standing(&self, thread: ThreadId) -> Standing {
        match self {
            Place::Running(runner) if *runner == thread => Standing::Current,
            Place::Running(_) => Standing::Elsewhere,
            Place::Fresh { .. } | Place::Asleep(_) => Standing::Ready,
            Place::Ended => Standing::Ended,
        }
    }
}

/// `SwitchToFiber` のすること。
///
/// # 契約
/// - 後: 続けられるファイバーだけ `Go`、今のファイバーは `Myself` @kani(fiber_acts)
const fn switching(standing: Standing) -> Act {
    match standing {
        Standing::Current => Act::Myself,
        Standing::Ready => Act::Go,
        Standing::Elsewhere | Standing::Ended => Act::Refuse,
    }
}

/// `DeleteFiber` のすること。
///
/// # 契約
/// - 後: 動いていないファイバーは `Go`、今のファイバーは `Myself` @kani(fiber_acts)
const fn deleting(standing: Standing) -> Act {
    match standing {
        Standing::Current => Act::Myself,
        Standing::Ready | Standing::Ended => Act::Go,
        Standing::Elsewhere => Act::Refuse,
    }
}

/// 一つのファイバー。
#[derive(Debug, Save)]
struct Fiber {
    /// 制御の値を持つファイバーなら、眠る間の (まだ動いていなければ始めの) 値。
    #[save(1)]
    floats: Option<Floats>,
    #[save(2)]
    place: Place,
}

/// プロセスのファイバー。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Fibers {
    /// 記録の番地から。
    #[save(1)]
    known: BTreeMap<u32, Fiber>,
    /// スレッドの上で今動いているファイバー。
    #[save(2)]
    current: BTreeMap<ThreadId, u32>,
}

impl Fibers {
    /// `thread` の上で動いているファイバーの記録の番地。
    ///
    /// # 契約
    /// - 拒む: ファイバーでなければ `None`
    /// - 後: ファイバーにしたスレッドなら今のファイバー、他は `None` @test(sake::guests fiber::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    fn current(&self, thread: ThreadId) -> Option<u32> {
        self.current.get(&thread).copied()
    }

    /// 終わったスレッドの上で動いていたファイバーを、スタックの無いものにする (スタックはスレッドと一緒に放す)。
    ///
    /// # 契約
    /// - 後: スレッドは今のファイバーを持たず、そのファイバーは `Ended` @test(sake::guests fiber::the_default_host_matches_windows)
    /// - 変える: self
    pub(in crate::win) fn thread_exited(&mut self, thread: ThreadId) {
        if let Some(record) = self.current.remove(&thread)
            && let Some(fiber) = self.known.get_mut(&record)
        {
            fiber.place = Place::Ended;
        }
    }
}

/// フラグ `flags` が制御の値を持つファイバーを頼むか。
///
/// # 契約
/// - 拒む: 決まりの無いビットがあれば `None`
/// - 後: FIBER_FLAG_FLOAT_SWITCH なら真、0 なら偽 @kani(fiber_flags)
///
/// 篩型で絞らない: フラグはゲストの値で、u32 の全ての値をとる
const fn keeps_floats(flags: u32) -> Option<bool> {
    match flags {
        0 => Some(false),
        FLOAT_SWITCH => Some(true),
        _ => None,
    }
}

/// 今のファイバーが `current` のスレッドをファイバーにするときの、制御の値を持つか。
///
/// # 契約
/// - 拒む: 知らないフラグなら INVALID_PARAMETER、もうファイバーなら ALREADY_FIBER (フラグが先)
/// - 後: フラグの通り @kani(fiber_conversion)
///
/// 篩型で絞らない: フラグはゲストの値で、u32 の全ての値をとる
const fn converts(current: Option<u32>, flags: u32) -> Result<bool, WinError> {
    match (keeps_floats(flags), current) {
        (None, _) => Err(WinError::INVALID_PARAMETER),
        (Some(_), Some(_)) => Err(WinError::ALREADY_FIBER),
        (Some(keeps), None) => Ok(keeps),
    }
}

/// 今のファイバーが `current` のスレッドを普通のスレッドに戻すときの、放す記録。
///
/// # 契約
/// - 拒む: ファイバーでなければ ALREADY_THREAD
/// - 後: 今のファイバーの記録 @kani(fiber_conversion)
///
/// 篩型で絞らない: 番地はどの値でも
const fn reverts(current: Option<u32>) -> Result<u32, WinError> {
    match current {
        Some(record) => Ok(record),
        None => Err(WinError::ALREADY_THREAD),
    }
}

/// 今のファイバーが `current` のスレッドがファイバーか (`IsThreadAFiber` の答え)。
///
/// # 契約
/// - 後: ファイバーなら TRUE、他は FALSE @kani(fiber_conversion)
///
/// 篩型で絞らない: 番地はどの値でも
const fn is_fiber(current: Option<u32>) -> u32 {
    match current {
        Some(_) => TRUE,
        None => FALSE,
    }
}

/// 頼まれた大きさと実行ファイルのヘッダ `image` の値から決めた、スタックの大きさ (0 はヘッダの値)。
///
/// # 契約
/// - 後: 0 でない大きさはそのまま、0 はヘッダの値 @kani(fiber_stack_sizes)
///
/// 篩型で絞らない: 大きさはゲストの値で、u32 の全ての値をとる
const fn sizes(image: StackSizes, commit: u32, reserve: u32) -> StackSizes {
    StackSizes { reserve: if reserve == 0 { image.reserve } else { reserve }, commit: if commit == 0 { image.commit } else { commit } }
}

/// 記録のブロックを取り、先頭に引数 `parameter` を書く。
///
/// # 契約
/// - 拒む: ヒープに書けなければ内部の不変条件の違反。取れなければ `None`
/// - 後: 先頭が `parameter` の、新しいブロックの番地 @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Option<u32>, End>)]
fn record(ctx: &mut Ctx<'_, '_, Kernel32>, parameter: u32) -> Result<Option<u32>, End> {
    let Some(record) = heap::alloc_bytes(ctx, RECORD, true)? else { return Ok(None) };
    let process = ctx.process();
    abi::write_u32(process, ctx.env(), Va::new(record), parameter).or_fault()?.map_err(|_| state("ファイバーの記録へ書けない"))?;
    Ok(Some(record))
}

/// 今のスレッドのスレッド環境の、ファイバーの欄に書く。
///
/// # 契約
/// - 拒む: スレッドの状態が無いか、書けなければ内部の不変条件の違反
/// - 後: 欄は `value` @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くために借りる。書けなければ欄は前のまま
///
/// 篩型で絞らない: 値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<(), End>)]
fn show_current(ctx: &mut Ctx<'_, '_, Kernel32>, value: u32) -> Result<(), End> {
    let teb = ctx.core().threads.get(&ctx.thread()).ok_or(state("スレッドの状態が無い"))?.teb;
    let process = ctx.process();
    abi::write_u32(process, ctx.env(), teb.wrapping_add(TEB_FIBER), value).or_fault()?.map_err(|_| state("スレッド環境へ書けない"))
}

/// # 契約
/// - 拒む: 下の `ConvertThreadToFiberEx` と同じ
/// - 後: フラグ 0 の `ConvertThreadToFiberEx` と同じ @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記録を取った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn convert_thread_to_fiber(ctx: &mut Ctx<'_, '_, Kernel32>, (parameter,): (Va,)) -> Result<Reply, End> {
    convert_thread_to_fiber_ex(ctx, (parameter, Flags(0)))
}

/// # 契約
/// - 拒む: スレッド環境か記録に書けなければ内部の不変条件の違反
/// - 後: 今のスレッドをファイバーにして記録の番地を返す (最後のエラーは変えない)。知らないフラグなら INVALID_PARAMETER、もうファイバーなら ALREADY_FIBER、記録を取れなければ NOT_ENOUGH_MEMORY で 0 @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記録を取った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags)) -> Result<Reply, End>)]
fn convert_thread_to_fiber_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (parameter, flags): (Va, Flags)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let keeps = match converts(ctx.dll().fibers.current(thread), flags.0) {
        Ok(keeps) => keeps,
        Err(error) => return ctx.fail(error, 0),
    };
    let Some(made) = record(ctx, parameter.get())? else { return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0) };
    show_current(ctx, made)?;
    let fibers = &mut ctx.dll_mut().fibers;
    fibers.known.insert(made, Fiber { floats: keeps.then_some(FRESH_FLOATS), place: Place::Running(thread) });
    fibers.current.insert(thread, made);
    Ok(Reply::Return(made))
}

/// # 契約
/// - 拒む: スレッド環境に書けないか、記録のブロックが無ければ内部の不変条件の違反
/// - 後: 今のファイバーの記録を放して普通のスレッドに戻し TRUE (スタックと FLS の欄はスレッドに残る)。ファイバーでなければ ALREADY_THREAD で FALSE @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッド環境に書いた後で止まる
fn convert_fiber_to_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    let record = match reverts(ctx.dll().fibers.current(thread)) {
        Ok(record) => record,
        Err(error) => return ctx.fail(error, FALSE),
    };
    show_current(ctx, 0)?;
    let fibers = &mut ctx.dll_mut().fibers;
    fibers.current.remove(&thread);
    fibers.known.remove(&record);
    heap::return_bytes(ctx, record, "ファイバーの記録のブロックが無い")?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 下の `CreateFiberEx` と同じ
/// - 後: 確定する大きさだけを頼む `CreateFiberEx` と同じ @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スタックを取った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (大きさは中で確かめる)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (DataLength, Va, Va)) -> Result<Reply, End>)]
fn create_fiber(ctx: &mut Ctx<'_, '_, Kernel32>, (stack, start, parameter): (DataLength, Va, Va)) -> Result<Reply, End> {
    create_fiber_ex(ctx, (stack, DataLength(0), Flags(0), start, parameter))
}

/// # 契約
/// - 拒む: スタックか記録に書けなければ内部の不変条件の違反
/// - 後: スタックを取り、最初の切り替えで `start` から始まるファイバーを作って記録の番地を返す。知らないフラグなら INVALID_PARAMETER、スタックが入らない大きさなら [`reservation`] のエラー、取れなければ NOT_ENOUGH_MEMORY で 0 @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スタックを取った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (大きさは中で確かめる)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (DataLength, DataLength, Flags, Va, Va)) -> Result<Reply, End>)]
fn create_fiber_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (commit, reserve, flags, start, parameter): (DataLength, DataLength, Flags, Va, Va)) -> Result<Reply, End> {
    let Some(keeps) = keeps_floats(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    let len = match reservation(sizes(ctx.core().stack, commit.0, reserve.0), Asked::Commit(0)) {
        Ok(len) => len,
        Err(error) => return ctx.fail(error, 0),
    };
    let Ok(allocation) = needs::allocate(ctx, len, Origin::Stack)? else { return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0) };
    let Some(made) = record(ctx, parameter.get())? else {
        needs::release(ctx, allocation)?;
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0);
    };
    let stack = Stack { allocation, top: allocation.wrapping_add(len.get()).get(), limit: allocation.get() };
    ctx.dll_mut().fibers.known.insert(made, Fiber { floats: keeps.then_some(FRESH_FLOATS), place: Place::Fresh { start: start.get(), parameter: parameter.get(), stack } });
    Ok(Reply::Return(made))
}

/// # 契約
/// - 拒む: 知らない番地と、他のスレッドの上で動いているファイバーは `End`
/// - 後: 今のファイバーならスレッドを終了コード 1 で終える。他は FLS の後始末を呼んでから、スタックと記録を放す @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 放す途中で止まる
///
/// 篩型で絞らない: 番地はゲストの値で、表に無ければ止める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Requests, (Va,)) -> Result<Reply, End>)]
fn delete_fiber(ctx: &mut Ctx<'_, '_, Kernel32>, requests: Requests<'_, '_>, (record,): (Va,)) -> Result<Reply, End> {
    const API: &str = "DeleteFiber";
    let thread = ctx.thread();
    let place = &ctx.dll().fibers.known.get(&record.get()).ok_or(unsupported(API, Kernel32Case::FiberUnknown))?.place;
    match deleting(place.standing(thread)) {
        Act::Myself => return needs::end_thread(ctx, requests, 1),
        Act::Refuse => return Err(unsupported(API, Kernel32Case::FiberElsewhere)),
        Act::Go => {}
    }
    let pending = fls::listed(ctx.dll_mut().fls.fiber_ends(record.get()));
    match fls::cleanups(pending, FlsDone::Fiber(record.get())) {
        Some(reply) => Ok(reply),
        None => release(ctx, record.get()),
    }
}

/// FLS の後始末を終えた眠っているファイバーの、スタックと記録を放す。
///
/// # 契約
/// - 拒む: 後始末の間にファイバーが動き始めたか消えたか、放せなければ `End`
/// - 後: ファイバーは無く、スタックと記録は放してある @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 放す途中で止まる
///
/// 篩型で絞らない: 番地は表に無ければ止める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Reply, End>)]
pub(in crate::win) fn release(ctx: &mut Ctx<'_, '_, Kernel32>, record: u32) -> Result<Reply, End> {
    const API: &str = "DeleteFiber";
    let fiber = ctx.dll_mut().fibers.known.remove(&record).ok_or(unsupported(API, Kernel32Case::FiberUnknown))?;
    match fiber.place {
        Place::Running(_) => return Err(unsupported(API, Kernel32Case::FiberElsewhere)),
        Place::Fresh { stack, .. } => needs::release(ctx, stack.allocation)?,
        Place::Asleep(asleep) => needs::release(ctx, asleep.stack.allocation)?,
        Place::Ended => {}
    }
    heap::return_bytes(ctx, record, "ファイバーの記録のブロックが無い")?;
    Ok(Reply::Return(0))
}

/// 切り替えの頼み ([`Windows::switch_fiber`] が扱う)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
const fn switch_to_fiber(_: &mut Ctx<'_, '_, Kernel32>, (record,): (Va,)) -> Result<Reply, End> {
    Ok(Reply::Fiber(record.get()))
}

/// # 契約
/// - 拒む: なし
/// - 後: 今のスレッドがファイバーなら TRUE、他は FALSE。最後のエラーは変えない @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn is_thread_a_fiber(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(is_fiber(ctx.dll().fibers.current(ctx.thread()))))
}

/// 制御の値 `now` のスレッドを離れるファイバーの、眠る間に持つ値。`kept` は前に持っていた値。
///
/// # 契約
/// - 拒む: なし
/// - 後: 制御の値を持つファイバーなら `now`、他は `None` @kani(fiber_floats)
const fn left_floats(kept: Option<Floats>, now: Floats) -> Option<Floats> {
    match kept {
        Some(_) => Some(now),
        None => None,
    }
}

/// 今の制御の値。
const fn floats_of(cpu: &Cpu) -> Floats {
    Floats { x87: cpu.fpu.control(), sse: cpu.sse.mxcsr_bits() }
}

impl Windows {
    /// スレッド `thread` を、今のファイバーから記録 `target` のファイバーへ切り替える。`frame` は SwitchToFiber から戻る枠。
    ///
    /// # 契約
    /// - 前: `thread` は SwitchToFiber を呼んだスレッド @caller
    /// - 拒む: 知らない番地・他のスレッドの上で動いているか終わったファイバーは `End`。スレッド環境かスタックに触れられなければ内部の不変条件の違反
    /// - 後: 今のファイバーを `frame` で戻る所で眠らせ、`target` を眠った所か始める関数から続ける。今のファイバー自身ならそのまま戻る。ファイバーでないスレッドならアクセス違反を上げる @test(sake::guests fiber::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スレッド環境に書いた後で止まる
    /// - 順序: 今のファイバーを眠らせてから、次のファイバーを取り出す
    ///
    /// 篩型で絞らない: 番地はゲストの値で、表に無ければ止める
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Frame, u32) -> Result<(), End>)]
    pub(in crate::win) fn switch_fiber(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, target: u32) -> Result<(), End> {
        const API: &str = "SwitchToFiber";
        let teb = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        let words = self.stack_words(env, teb)?;
        let Some(from) = self.own.kernel32.fibers.current(thread) else {
            return self.raise(env, thread, violation(frame.ret, words.fiber.wrapping_add(SAVED_FIRST), Touch::Write));
        };
        let place = &self.own.kernel32.fibers.known.get(&target).ok_or(unsupported(API, Kernel32Case::FiberUnknown))?.place;
        match switching(place.standing(thread)) {
            Act::Myself => return self.resume(env, thread, frame, 0),
            Act::Refuse => return Err(unsupported(API, Kernel32Case::FiberElsewhere)),
            Act::Go => {}
        }
        let entry = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        let mut cpu = entry.cpu;
        cpu.eip = frame.ret;
        cpu.set_reg(Reg::Esp, frame.esp);
        let stack = Stack { allocation: entry.stack, top: words.top, limit: words.limit };
        let asleep = Asleep { cpu, chain: words.chain, stack, callbacks: std::mem::take(&mut entry.callbacks) };
        let floats = floats_of(&entry.cpu);
        let fibers = &mut self.own.kernel32.fibers;
        let left = fibers.known.get_mut(&from).ok_or(state("今のファイバーが無い"))?;
        left.place = Place::Asleep(Box::new(asleep));
        left.floats = left_floats(left.floats, floats);
        fibers.current.insert(thread, target);
        let next = fibers.known.get_mut(&target).ok_or(state("次のファイバーが無い"))?;
        let kept = next.floats;
        let next = match std::mem::replace(&mut next.place, Place::Running(thread)) {
            Place::Fresh { start, parameter, stack } => self.first_run(env, start, parameter, stack)?,
            Place::Asleep(asleep) => *asleep,
            Place::Running(_) | Place::Ended => return Err(state("次のファイバーが眠っていない")),
        };
        self.own.kernel32.fls.switch(thread, Turn { from, to: target });
        self.show_stack(env, teb, target, &next)?;
        let entry = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        let (fs_base, gs_base) = (entry.cpu.fs_base, entry.cpu.gs_base);
        entry.cpu.regs = next.cpu.regs;
        entry.cpu.fs_base = fs_base;
        entry.cpu.gs_base = gs_base;
        if let Some(Floats { x87, sse }) = kept {
            entry.cpu.fpu.set_control(x87);
            entry.cpu.sse.set_mxcsr_bits(sse);
        }
        entry.stack = next.stack.allocation;
        entry.callbacks = next.callbacks;
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// スレッド環境 `teb` の、例外の登録の先頭とスタックの範囲と今のファイバーの欄。
    ///
    /// # 契約
    /// - 拒む: スレッド環境を読めなければ内部の不変条件の違反
    /// - 後: 四つの欄の値 @test(sake::guests fiber::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
    fn stack_words(&self, env: &mut Env<'_>, teb: Va) -> Result<StackWords, End> {
        let read = abi::batch(self.core.process, env, |memory| {
            let chain = memory.read_u32(teb.wrapping_add(TEB_EXCEPTION_LIST))?;
            let top = memory.read_u32(teb.wrapping_add(TEB_STACK_BASE))?;
            let limit = memory.read_u32(teb.wrapping_add(TEB_STACK_LIMIT))?;
            let fiber = memory.read_u32(teb.wrapping_add(TEB_FIBER))?;
            Ok(StackWords { chain, top, limit, fiber })
        })?;
        read.map_err(|_: MemFault| state("スレッド環境を読めない"))
    }

    /// スレッド環境 `teb` に、次に動くファイバー `record` の欄を書く。
    ///
    /// # 契約
    /// - 拒む: スレッド環境に書けなければ内部の不変条件の違反
    /// - 後: 例外の登録の先頭・スタックの範囲・今のファイバーの欄は次のファイバーのもの @test(sake::guests fiber::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 前の欄を書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (書くだけ)
    #[flux_rs::spec(fn(&Self, &mut Env, Va, u32, &Asleep) -> Result<(), End>)]
    fn show_stack(&self, env: &mut Env<'_>, teb: Va, record: u32, next: &Asleep) -> Result<(), End> {
        let written = abi::batch(self.core.process, env, |memory| {
            memory.write_u32(teb.wrapping_add(TEB_EXCEPTION_LIST), next.chain)?;
            memory.write_u32(teb.wrapping_add(TEB_STACK_BASE), next.stack.top)?;
            memory.write_u32(teb.wrapping_add(TEB_STACK_LIMIT), next.stack.limit)?;
            memory.write_u32(teb.wrapping_add(TEB_FIBER), record)
        })?;
        written.map_err(|_| state("スレッド環境へ書けない"))
    }

    /// 一度も動いていないファイバーのスタック `stack` に始めの形を置き、引数 `parameter` の関数 `start` から始まる状態を作る。
    ///
    /// # 契約
    /// - 拒む: スタックに書けなければ `End`
    /// - 後: 戻り先 (スレッドの終わりの入口)・引数・例外の登録の底を積み、`start` から始まる状態 @test(sake::guests fiber::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — スタックに書く途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self, &mut Env, u32, u32, Stack) -> Result<Asleep, End>)]
    fn first_run(&self, env: &mut Env<'_>, start: u32, parameter: u32, stack: Stack) -> Result<Asleep, End> {
        let esp = Va::new(stack.top).wrapping_add(16u32.wrapping_neg());
        let bottom = esp.wrapping_add(8);
        let written = abi::batch(self.core.process, env, |memory| {
            memory.write_u32(esp, GATE_FIRST)?;
            memory.write_u32(esp.wrapping_add(4), parameter)?;
            memory.write_u32(bottom, NO_HANDLER)?;
            memory.write_u32(bottom.wrapping_add(4), Self::bottom_gate())
        })?;
        written.map_err(|_| state("ファイバーのスタックへ書けない"))?;
        let mut cpu = Cpu::new(start);
        cpu.set_reg(Reg::Esp, esp.get());
        Ok(Asleep { cpu, chain: bottom.get(), stack, callbacks: Vec::new() })
    }
}

#[cfg(kani)]
mod proofs;
