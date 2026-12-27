//! 名前から住所を引く関数 (ws2_32 の `getaddrinfo`・`freeaddrinfo`)。
//!
//! 引き方の規則は [`sake_net_core::winsock::resolve`]。よその機械の名前は、呼ぶ側が外との通信を引き受けていれば呼ぶ側に引かせ、
//! 答えが来るまで呼んだスレッドを止める。引き受けていなければ引く相手 (DNS) がいないので、Windows 実機で誰も答えない名前
//! (guest/netname.golden) と同じに WSAHOST_NOT_FOUND を返す。WSAStartup の前と最後の
//! WSACleanup の後は WSANOTINITIALISED で、出力先は変えない。

use kome::{Deadline, Interruptible, WaitMode, WaitStart};
use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::{Pending, Reply};
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, Dll, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use sake_net_core::winsock::resolve::{Elsewhere, Entry, Failure, Place, Question, Shape, Stop, Unmeasured, encoded, resolve};
use sake_save::Save;

use crate::ws2_32::Ws2_32;
use crate::ws2_32::cases::Ws2_32Case;
use crate::ws2_32::waits;

/// 呼ぶ側の答えを待つ `getaddrinfo`。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Looking {
    /// 問いの番号。
    #[save(1)]
    pub(super) lookup: u64,
    /// 答えに付けるもの。
    #[save(2)]
    shape: Shape,
    /// 出力先。
    #[save(3)]
    found: Va,
}

/// 名前から住所を引く関数。
pub static APIS: [Api; 2] = [
    api!(Ws2_32, "getaddrinfo", getaddrinfo, loads Unmeasured),
    api!(Ws2_32, "freeaddrinfo", freeaddrinfo),
];

/// 読む名前の上限 (NI_MAXHOST)。
const NAME_LIMIT: usize = 1025;
/// ADDRINFOA の `ai_next` の位置。
const NEXT: u32 = 28;

/// Windows の番号。
const fn number_of(failure: Failure) -> WinError {
    match failure {
        Failure::Hints => WinError::WSA_NO_RECOVERY,
        Failure::Family => WinError::WSA_FAMILY_NOT_SUPPORTED,
        Failure::SocketType => WinError::WSA_KIND_NOT_SUPPORTED,
        Failure::Service => WinError::WSA_TYPE_NOT_FOUND,
        Failure::NotFound => WinError::WSA_HOST_NOT_FOUND,
        Failure::Invalid => WinError::WSA_INVALID,
    }
}

/// 確かめていない問いの事例。
const fn case_of(unmeasured: Unmeasured) -> Ws2_32Case {
    match unmeasured {
        Unmeasured::Flags => Ws2_32Case::ResolveHints,
        Unmeasured::OwnName => Ws2_32Case::ResolveOwnName,
        Unmeasured::CompatibleName => Ws2_32Case::ResolveCompatibleName,
        Unmeasured::ElsewhereDetail => Ws2_32Case::ResolveElsewhereDetail,
    }
}

/// `text` の指す文字列。0 なら `None`。
fn given(ctx: &mut Ctx<'_, '_, Ws2_32>, text: Va) -> Result<Option<Vec<u8>>, End> {
    const API: &str = "getaddrinfo";
    if text.get() == 0 {
        return Ok(None);
    }
    let read = abi::read_c_string(ctx.process(), ctx.env(), text, NAME_LIMIT).or_unsupported(API, Ws2_32Case::ResolveBadPointer)?;
    read.map(Some).ok_or(unsupported(API, Ws2_32Case::ResolveLongName))
}

/// 答えのブロックをゲストのヒープに後ろから並べ、先頭の番地を返す。
fn listed(ctx: &mut Ctx<'_, '_, Ws2_32>, entries: &[Entry]) -> Result<u32, End> {
    const API: &str = "getaddrinfo";
    let exhausted = || unsupported(API, Ws2_32Case::HeapExhausted);
    let mut next = 0;
    for entry in entries.iter().rev() {
        let size = encoded(entry, Place { at: 0, next }).and_then(|block| u32::try_from(block.len()).ok()).ok_or_else(exhausted)?;
        let at = ctx.heap_alloc(size)?.ok_or_else(exhausted)?;
        let block = encoded(entry, Place { at, next }).ok_or_else(exhausted)?;
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &block).or_unsupported(API, Ws2_32Case::ResolveBadPointer)?;
        next = at;
    }
    Ok(next)
}

/// `getaddrinfo(名前, 口, 引き方, 出力先)`。
///
/// # 契約
/// - 拒む: 確かめていない問いか、読み書きできない番地は `Unsupported`
/// - 後: 始めていなければ WSANOTINITIALISED (出力先は変えない)。断る問いは出力先へ NULL を書いて番号を返し、答えのある問いは
///   ヒープに並べた答えの先頭を出力先へ書いて 0 を返す。どちらも最後のエラーは返り値 @test(sake::guests winaddr::the_default_host_matches_windows)
/// - 後: 外との通信を引き受けていれば、よその機械の名前は呼ぶ側の答えが来るまで呼んだスレッドを止める @test(sake-cli::cli run_talks_to_a_server_outside)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn getaddrinfo(ctx: &mut Ctx<'_, '_, Ws2_32>, (node, service, hints, found): (Va, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "getaddrinfo";
    if ctx.dll().started == 0 {
        return ctx.fail(WinError::WSA_NOT_INITIALISED, WinError::WSA_NOT_INITIALISED.number());
    }
    let (node, service) = (given(ctx, node)?, given(ctx, service)?);
    let hints: [u32; 8] = if hints.get() == 0 { [0; 8] } else { abi::read_value(ctx.process(), ctx.env(), hints).or_unsupported(API, Ws2_32Case::ResolveBadPointer)? };
    abi::write_u32(ctx.process(), ctx.env(), found, 0).or_unsupported(API, Ws2_32Case::ResolveBadPointer)?;
    match resolve(Question { node: node.as_deref(), service: service.as_deref(), hints }, &sake_kernel32::COMPUTER_NAME) {
        Ok(entries) => answered(ctx, found, &entries),
        Err(Stop::Unmeasured(unmeasured)) => Err(unsupported(API, case_of(unmeasured))),
        Err(Stop::Failed(failure)) => refused(ctx, failure),
        Err(Stop::Elsewhere(asked)) => look_up(ctx, asked, found),
    }
}

/// 断る答えを返す。
fn refused(ctx: &mut Ctx<'_, '_, Ws2_32>, failure: Failure) -> Result<Reply, End> {
    let error = number_of(failure);
    ctx.fail(error, error.number())
}

/// 答え `entries` を並べて出力先 `found` へ渡す。
fn answered(ctx: &mut Ctx<'_, '_, Ws2_32>, found: Va, entries: &[Entry]) -> Result<Reply, End> {
    let first = listed(ctx, entries)?;
    abi::write_u32(ctx.process(), ctx.env(), found, first).or_unsupported("getaddrinfo", Ws2_32Case::ResolveBadPointer)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(0))
}

/// よその機械の名前を呼ぶ側に引かせる。引く相手がいなければ見つからない。
fn look_up(ctx: &mut Ctx<'_, '_, Ws2_32>, asked: Elsewhere, found: Va) -> Result<Reply, End> {
    if !ctx.beside().dll().machine.networked() {
        return refused(ctx, Failure::NotFound);
    }
    asked.shape.askable().map_err(|unmeasured| unsupported("getaddrinfo", case_of(unmeasured)))?;
    let lookup = ctx.beside().dll_mut().machine.look_up(asked.name);
    wait(ctx, Looking { lookup, shape: asked.shape, found })
}

/// 答え待ちで呼んだスレッドを止める。
fn wait(ctx: &mut Ctx<'_, '_, Ws2_32>, looking: Looking) -> Result<Reply, End> {
    let thread = ctx.thread();
    let process = ctx.core().process;
    let bell = waits::bell(ctx)?;
    match or_limit(ctx.env().kernel.wait(thread, &[bell], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => {
            ctx.dll_mut().looking.insert(thread, looking);
            ctx.beside().dll_mut().blocked.insert((process, thread), bell);
            Ok(Reply::Block(Pending::Leaf(Dll::Ws2_32)))
        }
        // 鈴は前の呼び出しの知らせが残っていた。
        Ok(WaitStart::Done(_)) => wait(ctx, looking),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// 鈴で起きた `getaddrinfo` を続ける。
pub(super) fn resumed(ctx: &mut Ctx<'_, '_, Ws2_32>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let process = ctx.core().process;
    let looking = ctx.dll_mut().looking.remove(&thread).ok_or(state("名前を引く呼び出しの覚えが無い"))?;
    ctx.beside().dll_mut().blocked.remove(&(process, thread));
    let Some(addresses) = ctx.beside().dll_mut().machine.answer_of(looking.lookup) else { return wait(ctx, looking) };
    match looking.shape.answered(&addresses) {
        Ok(entries) => answered(ctx, looking.found, &entries),
        Err(failure) => refused(ctx, failure),
    }
}

/// `freeaddrinfo(答え)`。
///
/// # 契約
/// - 拒む: `getaddrinfo` の答えでない番地は `Unsupported`
/// - 後: 並んだ答えのブロックを全て返す。最後のエラーは変えない @test(sake::guests winaddr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 返す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (Va,)) -> Result<Reply, End>)]
fn freeaddrinfo(ctx: &mut Ctx<'_, '_, Ws2_32>, (found,): (Va,)) -> Result<Reply, End> {
    const API: &str = "freeaddrinfo";
    let mut at = found.get();
    while at != 0 {
        let next: [u8; 4] = abi::read_value(ctx.process(), ctx.env(), Va::new(at.wrapping_add(NEXT))).or_unsupported(API, Ws2_32Case::ResolveBadPointer)?;
        if !ctx.heap_free(at) {
            return Err(unsupported(API, Ws2_32Case::ResolveBadPointer));
        }
        at = u32::from_le_bytes(next);
    }
    Ok(Reply::Return(0))
}
