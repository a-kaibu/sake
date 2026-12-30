//! モーダルのダイアログのメッセージの輪 (DialogBoxParamA の中の GetMessage・IsDialogMessage・DispatchMessage)。
//!
//! Windows 実機 (guest/dxmenu.golden): 子の上で左ボタンを押すと、子が押しボタンなら既定をその子へ移し、
//! 他ならダイアログへ DM_GETDEFID を送ってから、子へ渡す (DM_GETDEFID の番号は替わらない)。手続きから戻る度に、EndDialog が済んでいればダイアログを壊して
//! その値を返す。

use crate::seq::Words;
use kome::ThreadId;

use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::input::WM_LBUTTONDOWN;
use crate::User;
use crate::defproc::WM_DWMNCRENDERINGCHANGED;
use crate::msg::Dispatcher;
use crate::retrieve::{How, Out, Retrieve, retrieve_with};
use crate::seq::{self, Done, Send, Step};
use crate::{Filter, Hwnd, Message, Target, TickCount, WM_QUIT};
use sake_user32_core::changes::MessageRange;
use sake_user32_core::template::Template;
use sake::win::Reply;

use sake_user32_core::dialog::modal as plan;

use super::modal;

/// WM_KEYFIRST から WM_KEYLAST まで。
const KEYS: core::ops::RangeInclusive<u32> = 0x0100..=0x0109;
/// 関数の名前 (扱わない使い方の報告)。
const API: &str = "DialogBoxParamA";

/// DWM が枠を描く (WM_DWMNCRENDERINGCHANGED を受ける) 題名の欄のあるダイアログか。
///
/// # 契約
/// - 後: 題名の欄のあるウィンドウなら真 (Windows 実機 guest/dlgsplash.golden の枠だけのダイアログは受けない) @test(sake::guests dlgsplash::the_default_host_matches_windows)
pub(crate) fn framed_by_dwm(user: &User, hwnd: Hwnd) -> bool {
    user.window(hwnd.0).is_some_and(|window| crate::frame::captioned(window.style))
}

/// 作ったダイアログ `hwnd` のテンプレートを覚え、DWM が枠を描くダイアログ ([`framed_by_dwm`]) へは WM_DWMNCRENDERINGCHANGED (1) を
/// 作ったスレッドへ投函する。WM_INITDIALOG の中で取り出すと見せる前に届く (Windows 実機 guest/dlgacross.golden)。
///
/// # 契約
/// - 拒む: 投函の拒むもの
/// - 後: テンプレートを覚え、枠のあるダイアログなら投函した @test(sake::guests dlgacross::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — テンプレートを覚えた後で止まる
pub(super) fn register(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, template: Template) -> Result<(), End> {
    ctx.dll_mut().dialogs.insert(hwnd, (template, None));
    if framed_by_dwm(ctx.dll(), hwnd) {
        let thread = ctx.at().thread;
        crate::create::post_rendering(ctx, thread, hwnd, true)?;
    }
    Ok(())
}

/// 作るときに投函した WM_DWMNCRENDERINGCHANGED がまだ列にあれば取り出す。
///
/// # 契約
/// - 後: 取り出したら真。ゲストが先に受けていれば偽で何も変えない @test(sake::guests dlgfront::the_default_host_matches_windows)
pub(super) fn take_rendering(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> bool {
    let filter = Filter::new(Target::Window(hwnd), MessageRange { first: WM_DWMNCRENDERINGCHANGED, last: WM_DWMNCRENDERINGCHANGED });
    let now = ctx.now();
    ctx.dll_mut().take_posted(thread, filter, true, now).is_some()
}

/// 見せ終えたメッセージボックスの輪を始める: DWM が枠を描くダイアログ ([`framed_by_dwm`]) へは WM_DWMNCRENDERINGCHANGED (1) を投函してから取り出す。
///
/// # 契約
/// - 拒む: 投函か取り出しの拒むもの
/// - 後: 投函して [`next`] @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 投函した後で止まる
pub(crate) fn begin(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    if framed_by_dwm(ctx.dll(), hwnd) {
        let message = Message { hwnd: hwnd.0, message: WM_DWMNCRENDERINGCHANGED, wparam: 1, lparam: 0, time: TickCount::at(ctx.now()), pt: ctx.dll().desktop.cursor };
        let (user, _, env) = ctx.parts();
        crate::msg::post(user, env, thread, message)?;
    }
    next(ctx, thread, hwnd)
}

/// ダイアログ `hwnd` の輪の次: 終わっていれば壊し、他はメッセージを取り出す (無ければ待つ)。
///
/// # 契約
/// - 拒む: 手続きの中で壊されたダイアログ、取り出しの拒むもの
/// - 後: EndDialog が済んでいればダイアログ (EndDialog が何も送らずに活性から外してある) を壊してその値、他は次のメッセージを [`deliver`] へ渡す答え @test(sake::guests dxmenu::the_default_host_matches_windows)
pub(crate) fn next(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    let ended = modal(ctx.dll(), hwnd).ok_or(unsupported(API, User32Case::DialogDestroyedWhileCreating))?.ended;
    if let Some(value) = ended {
        ctx.dll_mut().dialogs.remove(&hwnd);
        ctx.dll_mut().message_boxes.remove(&hwnd);
        return crate::destroy::begin_destroy(ctx, hwnd.0, value);
    }
    retrieve_with(ctx, thread, Retrieve::new(Out::Dialog(hwnd), Filter { target: Target::Any, range: None }, How::Get))
}

/// 取り出したメッセージ `message` を、ダイアログ `hwnd` の輪として渡す。
///
/// # 契約
/// - 拒む: WM_QUIT、キー、ダイアログそのものの上の左ボタン、既定が DM_GETDEFID のボタンから移っている間の、押しボタンでない子の上の左ボタン なら `End` (測っていない)
/// - 後: 子の上の左ボタンはモジュールの説明の順で渡し、他は宛先の手続きへ送る。戻れば [`next`] @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 送り始めた後で止まる
pub(crate) fn deliver(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, message: Message) -> Result<Reply, End> {
    if message.message == WM_QUIT {
        return Err(unsupported(API, User32Case::ModalQuit));
    }
    super::modal_mut(ctx.dll_mut(), hwnd)?.idle_told = false;
    if KEYS.contains(&message.message) && ctx.dll().message_boxes.contains_key(&hwnd) {
        return crate::msgbox::key(ctx, thread, hwnd, message);
    }
    if KEYS.contains(&message.message) {
        return Err(unsupported(API, User32Case::ModalKeyboard));
    }
    let target = Hwnd(message.hwnd);
    if message.message == WM_LBUTTONDOWN && ctx.dll().root(target) == Some(hwnd) {
        let acts = plan::press(ctx.dll(), hwnd, target).map_err(|case| unsupported(API, case))?;
        let mut steps: Vec<Step> = acts.into_iter().map(super::end::step).collect();
        steps.push(Step::Send(Send::values(target, crate::message::words(API, message)?)));
        return seq::run(ctx, thread, steps, Done::Modal(hwnd));
    }
    dispatch_to(ctx, thread, hwnd, message)
}

/// WM_ENTERIDLE (wParam は MSGF_DIALOGBOX の 0、lParam はダイアログ)。
pub(crate) const WM_ENTERIDLE: u32 = 0x0121;

/// 輪の取り出すメッセージが無いときに、持ち主へ WM_ENTERIDLE を送る列。送り済みか、持ち主が無ければ `None` (そのまま待つ)。
/// DS_NOIDLEMSG のあるダイアログは、作るときに扱わない様式として拒んでいる。
///
/// # 契約
/// - 後: 持ち主があって送っていなければ、覚えて送り、戻れば [`next`] @test(sake::guests dlgfront::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 覚えた後で止まる
pub(crate) fn idle(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Option<Reply>, End> {
    if ctx.dll().message_boxes.contains_key(&hwnd) {
        return Ok(None);
    }
    let Some(state_now) = modal(ctx.dll(), hwnd) else { return Ok(None) };
    let (Some(owner), false) = (state_now.owner, state_now.idle_told) else { return Ok(None) };
    super::modal_mut(ctx.dll_mut(), hwnd)?.idle_told = true;
    let steps = vec![Step::Send(Send::values(owner, Words { message: WM_ENTERIDLE, wparam: 0, lparam: hwnd.0 }))];
    seq::run(ctx, thread, steps, Done::Modal(hwnd)).map(Some)
}

/// メッセージ `message` を宛先の手続きへ送り、戻れば [`next`]。
pub(crate) fn dispatch_to(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, message: Message) -> Result<Reply, End> {
    match crate::msg::dispatch(ctx, message, Dispatcher::Dialog(hwnd))? {
        Reply::Return(_) => next(ctx, thread, hwnd),
        reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_)) => Ok(reply),
    }
}
