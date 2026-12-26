//! `select` と `__WSAFDIsSet`。
//!
//! 集合の扱いは `sake-net-core` の `winsock::select`、ソケットが読める・書けるかは `winsock::stream` の表で、ここはゲストの
//! fd_set (数と番号の列) を読んで書き戻す。Windows 実機 (guest/winselect.golden) で測った、残りの規則:
//! - 集合が一つも無いか全て空なら WSAEINVAL、ソケットでない番号があれば WSAENOTSOCK で、集合は変えない。
//! - 待っている間に閉じた、読む集合だけのソケットは、読めるとして返る。

use kome::{Deadline, Instant};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Number, SocketHandle};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, SocketKey};
use sake_net_core::socket::Lookup;
use sake_net_core::winsock::select::{Interest, SETS, deadline, distinct, gather};
use sake_save::Save;

use crate::ws2_32::Ws2_32;
use crate::ws2_32::bound::{owner, traits};
use crate::ws2_32::cases::Ws2_32Case;
use crate::ws2_32::socket::{SOCKET_ERROR, find, held};
use crate::ws2_32::waits::{self, Call, Step, Waiting};

/// 集合の関数。
pub static APIS: [Api; 2] = [
    api!(Ws2_32, "__WSAFDIsSet", is_set),
    api!(Ws2_32, "select", select),
];

/// 読む集合の大きさの上限。
const LARGEST_SET: u32 = 4096;

/// 見ているソケット。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Member {
    #[save(1)]
    socket: u32,
    #[save(2)]
    key: SocketKey,
    #[save(3)]
    wanted: Interest,
}

/// 呼び出しの集合。
#[derive(Clone, Debug, Save)]
pub(super) struct Selection {
    /// 読む・書く・例外の集合の番地 (NULL は無い)。
    #[save(1)]
    sets: [Va; 3],
    /// 呼び出したときの各集合の番号 (重なりは無い)。
    #[save(4)]
    listed: [Vec<u32>; 3],
    #[save(2)]
    members: Vec<Member>,
    /// 期限 (ナノ秒)。無ければ待ち続ける。
    #[save(3)]
    until: Option<u64>,
}

/// fd_set `set` の番号。NULL は無し。
fn read_set(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, set: Va) -> Result<Vec<u32>, End> {
    if set.get() == 0 {
        return Ok(Vec::new());
    }
    let process = ctx.core().process;
    let count = abi::read_value::<u32>(process, ctx.env(), set).or_unsupported(api, Ws2_32Case::SocketBadPointer)?;
    if count > LARGEST_SET {
        return Err(unsupported(api, Ws2_32Case::LargeSocketSet));
    }
    let mut sockets = Vec::new();
    let mut at = set;
    for _ in 0..count {
        at = at.wrapping_add(4);
        sockets.push(abi::read_value::<u32>(process, ctx.env(), at).or_unsupported(api, Ws2_32Case::SocketBadPointer)?);
    }
    Ok(sockets)
}

/// `__WSAFDIsSet(ソケット, 集合)`。
///
/// # 契約
/// - 拒む: 読めない集合と 4096 を超える数は `Unsupported`
/// - 後: 集合に番号があれば 1、無ければ 0 @test(sake::guests winselect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むだけで何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va)) -> Result<Reply, End>)]
fn is_set(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, set): (SocketHandle, Va)) -> Result<Reply, End> {
    let sockets = read_set(ctx, "__WSAFDIsSet", set)?;
    Ok(Reply::Return(u32::from(sockets.contains(&socket.0))))
}

/// `select(無視する数, 読む集合, 書く集合, 例外の集合, 期限)`。
///
/// # 契約
/// - 拒む: 読めないか書けない引数、負の百万分の一秒、4096 を超える集合は `Unsupported`。最後のエラーを書けなければ End
/// - 後: モジュールの説明の規則で断るか、読める・書ける・例外のあるソケットが出るか期限まで待ち、集合を残ったものにして数を返す @test(sake::guests winselect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 集合を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (Number, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn select(ctx: &mut Ctx<'_, '_, Ws2_32>, (_, read, write, except, timeout): (Number, Va, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "select";
    let sets = [read, write, except];
    let [first, second, third] = [read_set(ctx, API, read)?, read_set(ctx, API, write)?, read_set(ctx, API, except)?];
    let listed = [distinct(&first), distinct(&second), distinct(&third)];
    let mut members = Vec::new();
    for (socket, wanted) in gather([&first, &second, &third]) {
        match find(ctx, API, socket)? {
            Ok(key) => members.push(Member { socket, key, wanted }),
            Err(error) => return ctx.fail(error, SOCKET_ERROR),
        }
    }
    let Some(&Member { socket, key, .. }) = members.first() else { return ctx.fail(WinError::WSA_INVALID, SOCKET_ERROR) };
    let until = if timeout.get() == 0 {
        None
    } else {
        let process = ctx.core().process;
        let time = abi::read_value::<[u8; 8]>(process, ctx.env(), timeout).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
        let [a, b, c, d, e, f, g, h] = time;
        let parts = (i32::from_le_bytes([a, b, c, d]), i32::from_le_bytes([e, f, g, h]));
        Some(deadline(ctx.now().nanos(), parts).ok_or(unsupported(API, Ws2_32Case::NegativeTimeout))?)
    };
    waits::run(ctx, Waiting { socket, key, call: Call::Select(Selection { sets, listed, members, until }) })
}

/// ソケット `member` の今の答え。閉じていれば、読む集合だけのソケットは読める。
fn answered(ctx: &mut Ctx<'_, '_, Ws2_32>, member: Member, now: u64) -> Result<Interest, End> {
    let Member { socket, key, wanted } = member;
    let handle = Handle(socket);
    if !matches!(ctx.dll().sockets.lookup(handle, held(ctx, handle)), Lookup::Open(open) if open == key) {
        if wanted.write || wanted.except {
            return Err(unsupported("select", Ws2_32Case::SocketHandleClosed));
        }
        return Ok(wanted);
    }
    let (transport, _) = traits(ctx, key)?;
    let owner = owner(ctx, key);
    Ok(wanted.met(ctx.beside().dll().machine.readiness(owner, transport, now)))
}

/// 一度確かめる。
pub(super) fn selecting(ctx: &mut Ctx<'_, '_, Ws2_32>, selection: Selection) -> Result<Step, End> {
    const API: &str = "select";
    let now = ctx.now().nanos();
    let mut met = Vec::new();
    for &member in &selection.members {
        met.push((member.socket, answered(ctx, member, now)?));
    }
    let ready = met.iter().any(|&(_, met)| met != Interest::default());
    if !ready && selection.until.is_none_or(|until| now < until) {
        return Ok(Step::Wait(Call::Select(selection)));
    }
    let mut total = 0u32;
    for ((set, out), sockets) in SETS.into_iter().zip(selection.sets).zip(&selection.listed) {
        if out.get() == 0 {
            continue;
        }
        let mut bytes = Vec::new();
        let mut count = 0u32;
        for &socket in sockets {
            if met.iter().any(|&(other, met)| other == socket && met.of(set)) {
                bytes.extend_from_slice(&socket.to_le_bytes());
                count = count.saturating_add(1);
            }
        }
        total = total.saturating_add(count);
        let process = ctx.core().process;
        abi::write_bytes(process, ctx.env(), out, &count.to_le_bytes()).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
        if !bytes.is_empty() {
            abi::write_bytes(process, ctx.env(), out.wrapping_add(4), &bytes).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
        }
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Step::Done(Reply::Return(total)))
}

/// 呼んだスレッドが起きる時刻: 期限と、例外の集合の接続が断られる時刻の早い方。
pub(super) fn wakes_at(ctx: &mut Ctx<'_, '_, Ws2_32>, selection: &Selection) -> Result<Deadline, End> {
    let now = ctx.now().nanos();
    let mut at = selection.until;
    for &Member { key, wanted, .. } in &selection.members {
        if wanted.except {
            let owner = owner(ctx, key);
            if let Some(refused) = ctx.beside().dll().machine.refusal_after(owner, now) {
                at = Some(at.into_iter().fold(refused, u64::min));
            }
        }
    }
    Ok(match at {
        Some(at) => Deadline::At(Instant::from_nanos(at)),
        None => Deadline::Never,
    })
}
