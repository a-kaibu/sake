//! モーダルのダイアログのメッセージの輪 (DialogBoxParamA の中の GetMessage・IsDialogMessage・DispatchMessage)。
//!
//! Windows 実機 (guest/dxmenu.golden): 子の上で左ボタンを押すと、子が押しボタンなら既定をその子へ移し、
//! 他ならダイアログへ DM_GETDEFID を送ってから、子へ渡す (DM_GETDEFID の番号は替わらない)。手続きから戻る度に、EndDialog が済んでいればダイアログを壊して
//! その値を返す。

use sake::win::step::MessageAnswer;
use kome::ThreadId;

use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::halted;
use crate::User;
use crate::defproc::WM_DWMNCRENDERINGCHANGED;
use crate::msg::Dispatcher;
use crate::retrieve::{How, Out, Retrieve, retrieve_with};
use crate::seq::{self, Done, Send, Step};
use crate::{Filter, Hwnd, Message, Target, TickCount};
use sake_user32_core::changes::MessageRange;
use sake_user32_core::template::Template;
use sake::win::Reply;

use sake_user32_core::dialog::modal::{self as plan, Route, Where};

use super::modal;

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
pub(super) fn register(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, template: Template, param: u64) -> Result<(), End> {
    ctx.dll_mut().dialogs.insert(hwnd, (template, None, param));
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
        if let Some(acts) = sake_user32_core::dialog::end::release_owner(ctx.layers().0, hwnd) {
            let acts = acts.map_err(|case| unsupported(API, case))?;
            return seq::run(ctx, thread, acts.into_iter().map(super::end::step).collect(), Done::Modal(hwnd));
        }
        ctx.dll_mut().dialogs.remove(&hwnd);
        ctx.dll_mut().message_boxes.remove(&hwnd);
        return crate::destroy::begin_destroy(ctx, hwnd.0, MessageAnswer::from_halves(value));
    }
    retrieve_with(ctx, thread, Retrieve::new(Out::Dialog(hwnd), Filter { target: Target::Any, range: None }, How::Get))
}

/// 取り出したメッセージ `message` を、ダイアログ `hwnd` の輪として渡す。
///
/// # 契約
/// - 拒む: WM_QUIT、[`plan::keys`] の拒むキー、ダイアログそのものの上の左ボタン、既定が DM_GETDEFID のボタンから移っている間の、押しボタンでない子の上の左ボタン なら `End` (測っていない)
/// - 後: キーは [`plan::keys`] の段で扱い、子の上の左ボタンはモジュールの説明の順で渡し、他は宛先の手続きへ送る。戻れば [`next`] @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests dlgkeys::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 送り始めた後で止まる
pub(crate) fn deliver(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, message: Message) -> Result<Reply, End> {
    let target = Hwnd(message.hwnd);
    let boxed = ctx.dll().message_boxes.contains_key(&hwnd);
    let route = plan::route(&message, Where { boxed, inside: ctx.dll().root(target) == Some(hwnd) }).map_err(|case| unsupported(API, case))?;
    super::modal_mut(ctx.dll_mut(), hwnd)?.idle_told = false;
    match route {
        Route::Box => crate::msgbox::key(ctx, thread, hwnd, message),
        Route::Keys => match plan::keys(ctx.dll(), hwnd, message) {
            Ok(Some(acts)) => seq::run(ctx, thread, acts.into_iter().map(super::end::step).collect(), Done::Modal(hwnd)),
            Ok(None) => dispatch_to(ctx, thread, hwnd, message),
            Err(halt) => match halted(API, ctx.at(), halt) {
                Err(end) => Err(end),
                Ok(_) => Err(state("キーの段を決めるときに番地に触れた")),
            },
        },
        Route::Press => {
            let acts = plan::press(ctx.dll(), hwnd, target).map_err(|case| unsupported(API, case))?;
            let mut steps: Vec<Step> = acts.into_iter().map(super::end::step).collect();
            steps.push(Step::Send(Send::values(target, crate::message::words(API, message)?)));
            seq::run(ctx, thread, steps, Done::Modal(hwnd))
        }
        Route::Dispatch => dispatch_to(ctx, thread, hwnd, message),
    }
}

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
    let Some(act) = modal(ctx.dll(), hwnd).and_then(|state_now| plan::idle(state_now, hwnd)) else { return Ok(None) };
    super::modal_mut(ctx.dll_mut(), hwnd)?.idle_told = true;
    let steps = vec![super::end::step(act)];
    seq::run(ctx, thread, steps, Done::Modal(hwnd)).map(Some)
}

/// メッセージ `message` を宛先の手続きへ送り、戻れば [`next`]。
pub(crate) fn dispatch_to(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, message: Message) -> Result<Reply, End> {
    match crate::msg::dispatch(ctx, message, Dispatcher::Dialog(hwnd))? {
        Reply::Return(_) => next(ctx, thread, hwnd),
        reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_)) => Ok(reply),
    }
}
