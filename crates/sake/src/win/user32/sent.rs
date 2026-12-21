//! 別のスレッド (別のプロセスのものも) のウィンドウへ送るメッセージ (`SendMessageA` の宛先が別のスレッド、`InSendMessage`)。
//!
//! Windows 実機 (808、guest/childproc.golden) で測った規則: 子のプロセスが親のウィンドウへ送ったメッセージは、親が
//! メッセージを取り出すときに投函より先に手続きへ渡り、その手続きの中の `InSendMessage` は TRUE。手続きの戻り値が
//! 送った側の `SendMessageA` の答え。後から投函したメッセージは送ったメッセージの後に取り出され、`InSendMessage` は FALSE。
//!
//! 送る側のスレッドは答えを待つ資源で止まり、受ける側が手続きから戻ると答えを書いて起こす。受ける側のスレッドが
//! 手続きへ渡す前か渡している間に終われば答えは 0 (Windows の文書の振る舞い)。別のプロセスへ送る、ポインタを渡す
//! かもしれないシステムのメッセージ (WM_USER より小さい番号) は、Windows が中身を写すので扱わない。送って待っている
//! スレッドへ別のスレッドが送ること (待つ間に受け取る) は測っていないので扱わない。

use kome::{Deadline, Interruptible, ObjectId, SignalMode, SignalSpec, ThreadId, WaitMode, WaitStart};

use super::api::WM_USER;
use super::seq::{Check, Send, Step};
use super::{Hwnd, Queue, User};
use crate::end::{End, or_limit};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::{Env, Pending, Reply, state};

/// 送ったメッセージの関数。
pub static APIS: [Api; 1] = [
    api!(User32, "InSendMessage", in_send_message),
];

/// 答えを待っている送り手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sending {
    /// 答えが書かれたら印の立つ資源 (送り手のプロセスが保持する)。
    pub object: ObjectId,
    /// 受け手の手続きの戻り値 (まだなら `None`)。
    pub result: Option<u32>,
}

/// 別のプロセスへ送れるメッセージか: 中身を写さない、アプリケーションの番号 (WM_USER 以上)。
///
/// # 契約
/// - 後: 同じプロセスならどの番号も真。別のプロセスなら WM_USER 以上だけ真 @kani(user_cross_process_message)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, bool) -> bool)]
pub(crate) const fn sendable(message: u32, same_process: bool) -> bool {
    same_process || message >= WM_USER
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
    let (sender, process) = (ctx.thread(), ctx.process());
    let same_process = ctx.env().kernel.process_of(receiver).map_err(End::from)? == process;
    if !sendable(message, same_process) {
        return Err(unsupported(api, User32Case::SystemMessageToOtherProcess));
    }
    if ctx.dll().sending.contains_key(&receiver) {
        return Err(unsupported(api, User32Case::SendToSendingThread));
    }
    let spec = SignalSpec::new(SignalMode::Consume, 1);
    let object = or_limit(ctx.env().kernel.create_object(process, spec))?.map_err(End::Limit)?;
    ctx.dll_mut().sending.insert(sender, Sending { object, result: None });
    let send = Send { check: Check::Reply(sender), ..Send::values(hwnd, message, wparam, lparam) };
    let (user, _, env) = ctx.parts();
    super::input::deliver(user, env, hwnd, vec![Step::Send(send)])?;
    match or_limit(ctx.env().kernel.wait(sender, &[object], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Reply)),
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
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 終わったスレッドの列の、答えを返す送る段と答えている途中の送り手へ 0 を答え、終わったスレッドの待ちを忘れる (待つ資源は
///   プロセスが生きていれば (`alive`) 放し、終わっていれば kome がプロセスとともに放す)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 途中まで答えて止まる
pub(crate) fn thread_exited(user: &mut User, env: &mut Env<'_>, thread: ThreadId, queue: Option<&Queue>, alive: bool) -> Result<(), End> {
    if let Some(sending) = user.sending.remove(&thread)
        && alive
    {
        let owner = env.kernel.process_of(thread).map_err(End::from)?;
        env.kernel.release_object(owner, sending.object)?;
    }
    let Some(queue) = queue else { return Ok(()) };
    let mut senders: Vec<ThreadId> = queue.replying.senders().to_vec();
    for step in &queue.incoming {
        match step {
            Step::Send(Send { check: Check::Reply(sender), .. }) => senders.push(*sender),
            Step::Send(_) | Step::Focus(_) | Step::FocusIfNone(_) | Step::Unfocus | Step::DropFocus | Step::Effect(_) | Step::Succeed | Step::Error(_) => {}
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
