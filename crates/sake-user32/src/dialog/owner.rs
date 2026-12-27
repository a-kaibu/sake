//! モーダルのダイアログの持ち主 (DialogBoxParamA の hWndParent)。
//!
//! Windows 実機 (guest/dlgowner.golden) で測った: 作る前に持ち主へ WM_CANCELMODE、WS_DISABLED を付けて WM_ENABLE (0) を送り、
//! EndDialog が WS_DISABLED を外して WM_ENABLE (1) を送る。見える持ち主は guest/dlgfront.golden。hWndParent が子なら、その一番上の親が持ち主になる。

use crate::seq::Words;
use sake_save::Save;
use kome::ThreadId;

use sake_user32_core::template::Template;
use super::super::seq::{self, Done, Effect, Send, Step};
use super::super::{Family, Hwnd, User, family};
use sake::end::End;
use sake::win::api::{FALSE, TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};

/// 作る前のダイアログ (持ち主を止めるメッセージを先に送る)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Opening {
    /// インスタンス。
    pub(super) instance: u32,
    /// テンプレート。
    pub(super) template: Template,
    /// 持ち主 (親の無いウィンドウ)。
    pub(super) owner: Option<Hwnd>,
    /// ダイアログの手続き。
    pub(super) dlgproc: u32,
    /// WM_INITDIALOG の引数。
    pub(super) param: u32,
    /// 開き方。
    pub(super) mode: super::Mode,
    /// W 版の関数で開いた。
    pub(super) wide: bool,
}

/// 持ち主があれば止めてから、ダイアログを作る。
///
/// # 契約
/// - 拒む: [`super::create`] の拒むもの
/// - 後: 持ち主が無ければ [`super::create`]。あれば WM_CANCELMODE・WS_DISABLED・WM_ENABLE (0) の列を始め、終われば [`open`] @test(sake::guests dlgowner::the_default_host_matches_windows)
/// - 順序: WM_CANCELMODE → (見える持ち主はフォーカスを外す) → WS_DISABLED → WM_ENABLE → ダイアログを作る
pub(super) fn disable_then_create(ctx: &mut Ctx<'_, '_, User>, opening: Opening) -> Result<Reply, End> {
    let Some(owner) = opening.owner else {
        return super::create(ctx, &opening);
    };
    let thread = ctx.at().thread;
    ctx.dll_mut().openings.entry(thread).or_default().push(opening);
    // 見える持ち主は、止める前に持ち主かその子にあるフォーカスを外す (Windows 実機 guest/dlgfront.golden)。持ち主の持つ
    // 別のウィンドウのフォーカスは残る (guest/dlgsibling.golden)。
    let user = ctx.dll();
    let inside = user.queues.get(&thread).and_then(|queue| queue.focus.hwnd()).is_some_and(|focus| focus == owner || user.windows.descendants(owner).contains(&focus));
    let unfocus = (inside && user.window(owner.0).is_some_and(crate::Window::visible)).then_some(Step::Unfocus);
    let mut steps = vec![Step::Send(Send::values(owner, Words { message: family::WM_CANCELMODE, wparam: 0, lparam: 0 }))];
    steps.extend(unfocus);
    steps.extend([Step::Effect(Effect::Disabled { hwnd: owner, disabled: true }), Step::Send(Send::values(owner, Words { message: family::WM_ENABLE, wparam: FALSE, lparam: 0 }))]);
    seq::run(ctx, thread, steps, Done::OpenDialog)
}

/// 開くときに止めた持ち主 `owner` を動かす段 (EndDialog)。
///
/// # 契約
/// - 後: 持ち主があれば WS_DISABLED を外して WM_ENABLE (1) を送る段、無ければ空 @test(sake::guests dlgowner::the_default_host_matches_windows)
pub(crate) fn enable_steps(owner: Option<Hwnd>) -> Vec<Step> {
    match owner {
        Some(owner) => vec![Step::Effect(Effect::Disabled { hwnd: owner, disabled: false }), Step::Send(Send::values(owner, Words { message: family::WM_ENABLE, wparam: TRUE, lparam: 0 }))],
        None => Vec::new(),
    }
}

/// DialogBoxParamA の hWndParent から決まる持ち主 (子なら一番上の親。Windows 実機 guest/dlgowner.golden の child)。
///
/// # 契約
/// - 拒む: 測っていない持ち主 (無い・止まっている・別のプロセス・別のスレッドの見えるウィンドウ) なら `DialogOwner`
/// - 後: 0 なら `None`、他は `owner` の一番上の親 (親が無ければそのもの) @test(sake::guests dlgowner::the_default_host_matches_windows)
pub(super) fn owner_of(ctx: &mut Ctx<'_, '_, User>, owner: u32) -> Result<Option<Hwnd>, End> {
    if owner == 0 {
        return Ok(None);
    }
    let thread = ctx.at().thread;
    let refused = || unsupported("DialogBoxParamA", User32Case::DialogOwner);
    let top = top_of(ctx, Hwnd(owner));
    let window = ctx.dll().window(top.0).ok_or_else(refused)?;
    let (holder, visible, disabled) = (window.thread, window.visible(), window.style & family::WS_DISABLED != 0);
    // 別のスレッドの持ち主は、同じプロセスの隠れたウィンドウを測った (guest/dlgacross.golden)。
    let measured = holder == thread || !visible && ctx.env().kernel.process_of(holder).map_err(End::from)? == ctx.process();
    if disabled || !measured {
        return Err(refused());
    }
    Ok(Some(top))
}

/// ウィンドウ `hwnd` の一番上の親 (子でなければそのもの)。モーダルの箱の持ち主になる。
///
/// # 契約
/// - 後: 子でなくなるまで親をたどったウィンドウ @test(sake::guests dlgowner::the_default_host_matches_windows)
pub(crate) fn top_of(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Hwnd {
    let mut top = hwnd;
    while let Some(Family::Child { parent, .. }) = ctx.dll().window(top.0).map(|window| window.family) {
        top = parent;
    }
    top
}

/// 持ち主を止め終えたダイアログを作る。
///
/// # 契約
/// - 拒む: 作る途中のダイアログが無ければ内部の不変条件の違反。他は [`super::create`] の拒むもの
/// - 後: スレッドの最後の作る途中のダイアログを外して [`super::create`] @test(sake::guests dlgowner::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 外した後で [`super::create`] が止まる
pub(crate) fn open(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<Reply, End> {
    let opening = ctx.dll_mut().openings.get_mut(&thread).and_then(Vec::pop).ok_or(state("作る途中のダイアログが無い"))?;
    super::create(ctx, &opening)
}
