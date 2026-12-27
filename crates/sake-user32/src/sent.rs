//! 別のスレッド (別のプロセスのものも) のウィンドウへ送るメッセージ (`SendMessageA` の宛先が別のスレッド、`SendNotifyMessageA`、
//! `InSendMessage`・`InSendMessageEx`)。
//!
//! Windows 実機 (808、guest/childproc.golden) で測った規則: 子のプロセスが親のウィンドウへ送ったメッセージは、親が
//! メッセージを取り出すときに投函より先に手続きへ渡り、その手続きの中の `InSendMessage` は TRUE。手続きの戻り値が
//! 送った側の `SendMessageA` の答え。後から投函したメッセージは送ったメッセージの後に取り出され、`InSendMessage` は FALSE。
//!
//! 送る側のスレッドは答えを待つ資源で止まり、受ける側が手続きから戻ると答えを書いて起こす。受ける側のスレッドが
//! 手続きへ渡す前か渡している間に終われば答えは 0 (Windows の文書の振る舞い)。別のプロセスへ送る、ポインタを渡す
//! かもしれないシステムのメッセージ (WM_USER より小さい番号) は、Windows が中身を写すので扱わない。送って待っている
//! スレッドへ別のスレッドが送ること (待つ間に受け取る) は測っていないので扱わない。
//!
//! `SendNotifyMessageA` (guest/notify.golden、808): 同じスレッドのウィンドウへはその場で手続きを呼び (`InSendMessage`・
//! `InSendMessageEx` は 0)、手続きの値に関わらず TRUE。別のスレッドのウィンドウへは待たずに TRUE を返し、受け手が取り出す
//! ときに投函より先に手続きへ渡る。その手続きの中の `InSendMessage` は TRUE、`InSendMessageEx` は ISMEX_NOTIFY (2)。どちらも
//! 最後のエラーを変えない。

#[cfg(kani)]
mod proofs;

use crate::seq::Words;
use sake_save::Save;
use sake::win::args::{Lresult, Reserved};
use kome::{Deadline, Interruptible, ObjectId, SignalMode, SignalSpec, ThreadId, WaitMode, WaitStart};

use super::api::WM_USER;
use super::seq::{Check, Send, Step};
use super::{Hwnd, Queue, User};
use sake::end::{End, or_limit};
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use crate::cases::User32Case;
use crate::then::Wait;
use sake::win::ctx::Ctx;
use sake::win::{Env, Reply, state};

/// 送ったメッセージの関数。
pub static APIS: [Api; 3] = [
    row!(User32, "InSendMessage", in_send_message),
    row!(User32, "InSendMessageEx", in_send_message_ex),
    row!(User32, "ReplyMessage", reply_message),
];

/// ISMEX_SEND (SendMessageA で送られた)。
const ISMEX_SEND: u32 = 1;
/// ISMEX_REPLIED (ReplyMessage で先に答えた)。
const ISMEX_REPLIED: u32 = 8;
/// ISMEX_NOTIFY (SendNotifyMessageA で送られた)。
const ISMEX_NOTIFY: u32 = 2;

/// 受け手が手続きで処理している、別のスレッドから送られたメッセージの送り手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Sender {
    /// SendMessageA で送り、答えを待っているスレッド。
    #[save(1)]
    Waiting(#[save(1)] ThreadId),
    /// SendNotifyMessageA で送った (答えを待たない)。
    #[save(2)]
    Notify,
}

/// 送り手の種類 (InSendMessageEx が見る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SenderKind {
    /// SendMessageA で送り、答えを待っている。
    Waiting,
    /// SendMessageA で送ったスレッドが、もう終わっている。
    Exited,
    /// SendNotifyMessageA で送った。
    Notify,
}

impl Sender {
    /// 送り手の種類。
    ///
    /// # 契約
    /// - 後: [`Sender::Waiting`] は [`SenderKind::Waiting`]、[`Sender::Notify`] は [`SenderKind::Notify`] @test(sake::guests notify::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    pub const fn kind(self) -> SenderKind {
        match self {
            Sender::Waiting(_) => SenderKind::Waiting,
            Sender::Notify => SenderKind::Notify,
        }
    }
}

/// 答えを待っている送り手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sending {
    /// 答えが書かれたら印の立つ資源 (送り手のプロセスが保持する)。
    #[save(1)]
    pub object: ObjectId,
    /// 受け手の手続きの戻り値 (まだなら `None`)。
    #[save(2)]
    pub result: Option<u32>,
}

/// 別のプロセスへ送れるメッセージか: 中身を写さない、アプリケーションの番号 (WM_USER 以上)。
///
/// # 契約
/// - 後: 同じプロセスならどの番号も真。別のプロセスなら WM_USER 以上だけ真 @kani(user_cross_process_message)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
pub(crate) const fn sendable(message: u32, same_process: bool) -> bool {
    same_process || message >= WM_USER
}

/// 別のスレッド `receiver` へ送る前の確かめ: 別のプロセスへのシステムのメッセージと、答えを待っているスレッドへの送りは測っていない。
///
/// # 契約
/// - 拒む: 別のプロセスへの WM_USER より小さい番号、答えを待っている受け手なら `Unsupported`。kome の失敗なら `End`
/// - 後: 送ってよい @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests notify::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, ThreadId, u32) -> Result<(), End>)]
fn refuse_unmeasured(ctx: &mut Ctx<'_, '_, User>, api: &'static str, receiver: ThreadId, message: u32) -> Result<(), End> {
    let process = ctx.process();
    let same_process = ctx.env().kernel.process_of(receiver).map_err(End::from)? == process;
    if !sendable(message, same_process) {
        return Err(unsupported(api, User32Case::SystemMessageToOtherProcess));
    }
    if ctx.dll().sending.contains_key(&receiver) {
        return Err(unsupported(api, User32Case::SendToSendingThread));
    }
    Ok(())
}

/// 別のスレッド `receiver` のウィンドウ `hwnd` へ送り、呼び出したスレッドを答えまで止める。
///
/// # 契約
/// - 拒む: 別のプロセスへのシステムのメッセージ、答えを待っているスレッドへの送り (どちらも測っていない) は `Unsupported`。
///   資源が尽きるか kome の失敗なら `End`
/// - 後: 受け手の列の他から来た処理の終わりへ、答えを返す送る段を積んで受け手を起こし、答えを待つ資源で呼び出したスレッドを止める
///   (guest/childproc.golden の proc.0x00000000) @test(sake::guests childproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 資源を作った後で止まる
/// - 順序: 待つ資源を作ってから段を積む
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, ThreadId, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn send_to_other_thread(ctx: &mut Ctx<'_, '_, User>, api: &'static str, receiver: ThreadId, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    send_waiting(ctx, api, receiver, Send::values(hwnd, Words { message, wparam, lparam }), Wait::Reply)
}

/// 列の段の `send` を、宛先のウィンドウを持つ別のスレッド `receiver` へ送り、呼び出したスレッドを答えまで止める。
///
/// Windows 実機 (808、guest/otherwin.golden の show): 別のスレッドのウィンドウへの SetWindowPos は、呼んだスレッドが
/// WM_WINDOWPOSCHANGING などを一つずつ送る。受け手の手続きの中の `InSendMessage` は TRUE で、呼んだ関数は全ての答えの後に返る。
///
/// # 契約
/// - 拒む: [`send_to_other_thread`] と同じ
/// - 後: 引数の中身 (WINDOWPOS や DC) は受け手が自分のスタックに作り、戻りも受け手が確かめる。答えが来ると [`super::seq::returned`] が
///   列の次の段へ進む @test(sake::guests otherwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 資源を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, &str, ThreadId, Send) -> Result<Reply, End>)]
pub(super) fn send_step(ctx: &mut Ctx<'_, '_, User>, api: &'static str, receiver: ThreadId, send: Send) -> Result<Reply, End> {
    send_waiting(ctx, api, receiver, send, Wait::StepReply)
}

/// `send` を別のスレッド `receiver` へ積み、呼び出したスレッドを `wait` で答えまで止める。
///
/// # 契約
/// - 拒む: 別のプロセスへのシステムのメッセージ、答えを待っているスレッドへの送り (どちらも測っていない) は `Unsupported`。
///   資源が尽きるか kome の失敗なら `End`
/// - 後: 受け手の列の他から来た処理の終わりへ、答えを返す送る段を積んで受け手を起こし、答えを待つ資源で呼び出したスレッドを
///   止める @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests otherwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 資源を作った後で止まる
/// - 順序: 待つ資源を作ってから段を積む
#[flux_rs::spec(fn(&mut Ctx<User>, &str, ThreadId, Send, Wait) -> Result<Reply, End>)]
pub(super) fn send_waiting(ctx: &mut Ctx<'_, '_, User>, api: &'static str, receiver: ThreadId, send: Send, wait: Wait) -> Result<Reply, End> {
    let (sender, process) = (ctx.thread(), ctx.process());
    refuse_unmeasured(ctx, api, receiver, send.message)?;
    let spec = SignalSpec::new(SignalMode::Consume, 1);
    let object = or_limit(ctx.env().kernel.create_object(process, spec))?.map_err(End::Limit)?;
    ctx.dll_mut().sending.insert(sender, Sending { object, result: None });
    let hwnd = send.hwnd;
    let send = Send { check: Check::Reply(sender), ..send };
    let (user, _, env) = ctx.parts();
    super::input::deliver(user, env, hwnd, vec![Step::Send(send)])?;
    match or_limit(ctx.env().kernel.wait(sender, &[object], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(wait.block(ctx)),
        Ok(WaitStart::Done(_)) => Err(state("答えを書く前に送り手の待ちが解けた")),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// 送り手 `sender` へ答え `result` を書いて起こす。送り手が既に終わっていれば何もしない。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 送り手が答えを待っていれば答えを書き、待つ資源の印を送り手のプロセスから立てる @test(sake::guests childproc::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 答えを書いた後で起こせずに止まる
///
/// 篩型で絞らない: 戻り値はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut User, &mut Env, ThreadId, u32) -> Result<(), End>)]
pub(super) fn answer(user: &mut User, env: &mut Env<'_>, sender: ThreadId, result: u32) -> Result<(), End> {
    let Some(sending) = user.sending.get_mut(&sender) else { return Ok(()) };
    sending.result = Some(result);
    let object = sending.object;
    super::msg::signal_from(env, sender, object)
}

/// 送り手の待ちが解けた: 答えを取り出し、待つ資源を放す。
///
/// # 契約
/// - 拒む: 答えを待っていない、または答えの無いまま解けたなら内部の不変条件の違反。kome の失敗なら `End`
/// - 後: 受け手の手続きの戻り値 (受け手が先に終われば 0) @test(sake::guests childproc::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 答えを外した後で資源を放せずに止まる
///
/// 篩型で絞らない: 戻り値はどの値でも (受け手の手続きの値を写すだけ)
#[flux_rs::spec(fn(&mut User, &mut Env, ThreadId) -> Result<u32, End>)]
pub(crate) fn answered(user: &mut User, env: &mut Env<'_>, sender: ThreadId) -> Result<u32, End> {
    let sending = user.sending.remove(&sender).ok_or(state("答えを待っていない送り手の待ちが解けた"))?;
    let result = sending.result.ok_or(state("答えの無いまま送り手の待ちが解けた"))?;
    let owner = env.kernel.process_of(sender).map_err(End::from)?;
    env.kernel.release_object(owner, sending.object)?;
    Ok(result)
}

/// 受け手のスレッドが終わった: 手続きへ渡す前と渡している間の送られたメッセージの送り手へ 0 を答える。送り手が終われば
/// 待ちを忘れる。
pub(crate) fn thread_exited(user: &mut User, env: &mut Env<'_>, thread: ThreadId, queue: Option<&Queue>, alive: bool) -> Result<(), End> {
    if let Some(sending) = user.sending.remove(&thread)
        && alive
    {
        let owner = env.kernel.process_of(thread).map_err(End::from)?;
        env.kernel.release_object(owner, sending.object)?;
    }
    let Some(queue) = queue else { return Ok(()) };
    let mut senders: Vec<ThreadId> = queue
        .replying
        .senders()
        .iter()
        .filter_map(|sender| match sender {
            (Sender::Waiting(thread), false) => Some(*thread),
            (Sender::Waiting(_), true) | (Sender::Notify, _) => None,
        })
        .collect();
    for step in queue.incoming() {
        match step {
            Step::Send(Send { check: Check::Reply(sender), .. }) => senders.push(*sender),
            Step::Send(_) | Step::Focus(_) | Step::FocusIfNone(_) | Step::FocusActivated(_) | Step::FocusBeforePaint(_) | Step::Unfocus | Step::DropFocus | Step::CarryShown(_) | Step::SameClient { .. } | Step::AskIcons(_) | Step::Accelerate(_, _) | Step::Dialog { .. } | Step::List { .. } | Step::Finish(_) | Step::Repaint(_) | Step::Paint(_) | Step::Painted(_) | Step::Effect(_) | Step::Quiet(_) | Step::Succeed | Step::Error(_) | Step::LoadCaption | Step::Derived { .. } | Step::Deferred(_) | Step::Postpone(_) | Step::Commit(_) | Step::Reframe(_) | Step::ShowAsync { .. } => {}
        }
    }
    for sender in senders {
        answer(user, env, sender, 0)?;
    }
    Ok(())
}

/// `InSendMessage()`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 呼び出したスレッドが別のスレッドから送られたメッセージを手続きで処理している間は TRUE、他は FALSE。最後のエラーは
///   変えない (guest/childproc.golden の proc.*) @test(sake::guests childproc::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 引数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<User>, ()) -> Result<Reply, End>)]
fn in_send_message(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    let replying = ctx.dll().queues.get(&thread).is_some_and(|queue| queue.replying.active());
    Ok(Reply::Return(if replying { TRUE } else { FALSE }))
}

/// 別のスレッド `receiver` のウィンドウ `hwnd` へ、答えを待たずに送る (SendNotifyMessageA)。
///
/// # 契約
/// - 拒む: 別のプロセスへのシステムのメッセージ、答えを待っているスレッドへの送り (どちらも測っていない) は `Unsupported`。
///   kome の失敗なら `End`
/// - 後: 受け手の列の他から来た処理の終わりへ、答えを返さない送る段を積んで受け手を起こし、TRUE を返して最後のエラーを変えない
///   (guest/notify.golden の other、proc.0x00002711) @test(sake::guests notify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 段を積んだ後で起こせずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, ThreadId, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn notify_other_thread(ctx: &mut Ctx<'_, '_, User>, api: &'static str, receiver: ThreadId, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    refuse_unmeasured(ctx, api, receiver, message)?;
    let send = Send { check: Check::Notify, ..Send::values(hwnd, Words { message, wparam, lparam }) };
    let (user, _, env) = ctx.parts();
    super::input::deliver(user, env, hwnd, vec![Step::Send(send)])?;
    Ok(Reply::Return(TRUE))
}

/// InSendMessageEx の答え: 一番内側の送り手 `innermost` の種類と、ReplyMessage で先に答えたか。
///
/// # 契約
/// - 後: 送り手が無ければ ISMEX_NOSEND (0)、SendNotifyMessageA なら ISMEX_NOTIFY (2)、SendMessageA なら ISMEX_SEND (1) で、先に答えていれば ISMEX_REPLIED (8) も (guest/notify.golden の in_send_ex、guest/queuestat.golden の sent.handled)。先に答えた送り手が終わっていれば、ISMEX_SEND でなく ISMEX_NOTIFY になる (guest/queuestat.golden の gone.handled) @kani(user_in_send_ex) @test(sake::guests notify::the_default_host_matches_windows) @test(sake::guests queuestat::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
pub(crate) const fn in_send_ex(innermost: Option<(SenderKind, bool)>) -> u32 {
    match innermost {
        None => 0,
        Some((SenderKind::Notify, _)) => ISMEX_NOTIFY,
        Some((SenderKind::Waiting | SenderKind::Exited, false)) => ISMEX_SEND,
        Some((SenderKind::Waiting, true)) => ISMEX_SEND | ISMEX_REPLIED,
        Some((SenderKind::Exited, true)) => ISMEX_NOTIFY | ISMEX_REPLIED,
    }
}

/// `InSendMessageEx(reserved)`。
///
/// # 契約
/// - 拒む: NULL でない予約は `Unsupported`
/// - 後: [`in_send_ex`] の答え。最後のエラーは変えない (guest/notify.golden) @test(sake::guests notify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むだけで、何も書かずに抜ける
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Reserved,)) -> Result<Reply, End>)]
fn in_send_message_ex(ctx: &mut Ctx<'_, '_, User>, (reserved,): (Reserved,)) -> Result<Reply, End> {
    const API: &str = "InSendMessageEx";
    if reserved.0 != 0 {
        return Err(unsupported(API, User32Case::InSendMessageExReserved));
    }
    let thread = ctx.thread();
    let innermost = ctx.dll().queues.get(&thread).and_then(|queue| queue.replying.innermost());
    let innermost = innermost.map(|(sender, replied)| {
        let kind = match sender {
            // 終わったスレッドの番号は kome が使い回さないので、状態を引けなければ終わっている。
            Sender::Waiting(waiting) if ctx.env().kernel.thread_phase(waiting).is_err() => SenderKind::Exited,
            Sender::Waiting(_) | Sender::Notify => sender.kind(),
        };
        (kind, replied)
    });
    Ok(Reply::Return(in_send_ex(innermost)))
}

/// `ReplyMessage(result)`: 別のスレッドから送られたメッセージの手続きの中で、返る前に送り手へ答える。
///
/// # 契約
/// - 拒む: SendNotifyMessageA で送られた手続きの中、kome の失敗なら `End`
/// - 後: まだ答えていない一番内側の送り手へ `result` を答えて起こし、TRUE。手続きの戻り値は使わない。送られた手続きの外か、もう答えていれば FALSE。最後のエラーは変えない @test(sake::guests queuestat::the_default_host_matches_windows) @test(sake::guests msgstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えたと覚えた後で起こせずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Lresult,)) -> Result<Reply, End>)]
fn reply_message(ctx: &mut Ctx<'_, '_, User>, (result,): (Lresult,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    match ctx.dll_mut().queues.get_mut(&thread).and_then(|queue| queue.replying.reply()) {
        None => Ok(Reply::Return(FALSE)),
        Some(Sender::Notify) => Err(unsupported("ReplyMessage", User32Case::ReplyToNotify)),
        Some(Sender::Waiting(sender)) => {
            let (user, _, env) = ctx.parts();
            answer(user, env, sender, result.0)?;
            Ok(Reply::Return(TRUE))
        }
    }
}
