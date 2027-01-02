//! ゲストのクラスの子のウィンドウの作成 (CreateWindowExA と CreateWindowExW の続き)。

use kome::ThreadId;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};
use sake_geom::Point;
use sake_user32_core::child::parent::{Corner, Parent, corner};
use sake_user32_core::child::Asked;
use sake_user32_core::styles as style_bits;
use sake_user32_core::template::Styles;

use crate::create::{CreateStep, CreationClass, creation_class, enlist};
use super::{insets, nonclient, show_steps, tell_parent};
use crate::User;
use crate::cases::User32Case;
use crate::api::{WM_CREATE, WS_VISIBLE};
use crate::seq;
use crate::{Family, Hwnd, Life, Role};

/// CreateWindowExA で WS_CHILD のウィンドウを作る親 `parent` のクライアントの左上。
///
/// # 契約
/// - 拒む: 無いウィンドウ・別のスレッドのウィンドウ・[`corner`] の拒む親ならその場合
/// - 後: [`corner`] の基の点 @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
fn parent_origin(user: &User, thread: ThreadId, parent: u32) -> Result<(i32, i32), User32Case> {
    let window = user.window(parent).ok_or(User32Case::MissingParent)?;
    if window.thread != thread {
        return Err(User32Case::OtherThreadParent);
    }
    match corner(Parent { family: window.family, life: window.life, ex_style: window.ex_style }).ok_or(User32Case::ParentNotAlive)? {
        Corner::Client => Ok((window.client().left, window.client().top)),
        Corner::Screen => Ok((0, 0)),
    }
}

/// CreateWindowExA か CreateWindowExW (`encoding`) で、ゲストのクラスの子のウィンドウを作り始める。
///
/// # 契約
/// - 拒む: [`parent_origin`]・[`insets`] の拒むもの、システムのクラス、メニューの名前のあるクラス、測っていないクラスのアイコンなら `End`。ウィンドウの番号が尽きれば `Limit`。クラスの名前を読めなければ access violation
/// - 後: 親が無ければ ERROR_INVALID_WINDOW_HANDLE、クラスが無ければ ERROR_CANNOT_FIND_WND_CLASS で 0。親が木から外れていれば、作ったウィンドウへ WM_NCDESTROY だけを送り、ERROR_INVALID_PARAMETER で 0 @test(sake::guests destroynest::the_default_host_matches_windows)。他は WS_VISIBLE をまだ立てない子を、親の子の並びの終わりに作成の途中として登録し、クラスのアイコンの最後のエラー ([`crate::class::icon::window_begins`]) だけを書いて WM_NCCREATE を送る @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests childwinw::the_default_host_matches_windows) @test(sake::guests classicon::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — クラスのウィンドウの数を足した後で、ウィンドウの番号が尽きるか、手続きが無いと分かって止まる
/// - 順序: クラスの数を足してからウィンドウを登録し、その後で最初のメッセージを送る
#[flux_rs::spec(fn(&mut Ctx<User>, crate::Encoding, [u32; 12]) -> Result<Reply, End>)]
pub(crate) fn create(ctx: &mut Ctx<'_, '_, User>, encoding: crate::Encoding, args: [u32; 12]) -> Result<Reply, End> {
    create_of(ctx, encoding, sake_user32_core::childframe::styled(args), None)
}

/// [`create`] のうち、クラスを名前で引かず、登録済みのシステムのクラス `system` (アトム) で作る。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: [`create`] と同じ @test(sake::guests tabpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`create`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, crate::Encoding, [u32; 12], Option<u16>) -> Result<Reply, End>)]
pub(crate) fn create_of(ctx: &mut Ctx<'_, '_, User>, encoding: crate::Encoding, args: [u32; 12], system: Option<u16>) -> Result<Reply, End> {
    let (api, thread) = (encoding.create_window(), ctx.thread());
    let [ex_style, class_name, title, style, x, y, cx, cy, parent, id, instance, param] = args;
    let asked = sake_user32_core::child::defaulted(Asked { x, y, cx, cy });
    let args = [ex_style, class_name, title, style, asked.x, asked.y, asked.cx, asked.cy, parent, id, instance, param];
    let freeing = match crate::api::window_or_fail(ctx, parent, 0)? {
        Ok(parent) => parent.life == Life::Freeing,
        Err(reply) => return Ok(reply),
    };
    let (left, top) = parent_origin(ctx.dll(), thread, parent).map_err(|case| unsupported(api, case))?;
    // WS_VSCROLL は、ComboBox を引き継いだクラスの WM_NCCREATE が外す。外さないクラスの見える子は作り終える前に [`created`] が拒む。
    insets(Styles { style: style_bits::without_vscroll(style), ex_style }).map_err(|case| unsupported(api, case))?;
    let parent = Hwnd(parent);
    let atom = match system {
        Some(atom) => atom,
        None => match creation_class(ctx, encoding, class_name, instance)? {
            Ok(CreationClass::Guest(atom)) => atom,
            Ok(CreationClass::System(_)) => return Err(unsupported(api, User32Case::ChildClassSystem)),
            Ok(CreationClass::Missing) => return ctx.fail(WinError::CANNOT_FIND_WND_CLASS, 0),
            Err(reply) => return Ok(reply),
        },
    };
    let class = ctx.dll().local.classes.get(&atom).ok_or(state("引いたクラスが無い"))?;
    if class.menu_name.is_some() {
        return Err(unsupported(api, User32Case::ChildClassMenu));
    }
    let entry_error = crate::class::icon::window_begins(ctx.dll_mut(), api, atom)?;
    let (hwnd, proc_addr, extra) = enlist(ctx.dll_mut(), atom)?;
    let cues = ctx.dll().marks.cues(parent);
    let window = sake_user32_core::window::NewWindow {
        atom,
        thread,
        proc_addr,
        style: style_bits::hidden(style),
        ex_style,
        instance,
        window: sake_user32_core::child::born(Point { x: left, y: top }, asked),
        client: crate::Rect::default(), visible: false,
        text: sake::text::Wide::default(),
        life: Life::Unborn,
        family: Family::Child { parent, id },
        children: Vec::new(),
    };
    ctx.parts().1.deeds.mark(sake::win::companions::Deed::Window);
    let (user, surfaces, _) = crate::needs::surfaces(ctx);
    user.open(surfaces, hwnd, window, crate::roles::Birth { role: Role::Guest, extra: sake::guest::host_len(extra), cues, size_pending: false });
    // 木から外した親の下では、番号を取ったウィンドウへ WM_NCDESTROY だけが届く (Windows 実機 guest/destroynest.golden の `t/tz/create t`)。
    if freeing {
        ctx.set_last_error(WinError::INVALID_PARAMETER)?;
        return crate::destroy::abandon(ctx, hwnd, sake::win::step::MessageAnswer::short(0));
    }
    user.windows.get_mut(parent).ok_or(state("子の親が無い"))?.children.push(hwnd);
    user.creating.insert(hwnd, args);
    if let Some(error) = entry_error {
        ctx.set_last_error(error)?;
    }
    nonclient::first_message(ctx, hwnd, parent, &args)
}

/// 子の WM_MOVE が戻った後: 子を生かし、親へ知らせ、WS_VISIBLE で作った子を見せる。
///
/// # 契約
/// - 拒む: 手続きが外さずに WS_VSCROLL の残った見える子 ([`insets`]) なら `ChildStyle`。作成の引数が無ければ内部の不変条件の違反
/// - 後: 子を生かして作成の引数を忘れ、親への WM_PARENTNOTIFY ([`tell_parent`]) と、WS_VISIBLE なら [`show_steps`] を送って子のハンドルを返す列を始める @test(sake::guests childwin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, Hwnd, u32) -> Result<Reply, End>)]
pub(crate) fn created(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, parent: Hwnd, id: u32) -> Result<Reply, End> {
    let [_, _, _, style, _, _, _, _, _, _, _, _] = ctx.dll_mut().creating.remove(&hwnd).ok_or(state("作成の途中のウィンドウの引数が無い"))?;
    let api = ctx.dll().encoding(hwnd).ok_or(state("作ったウィンドウの文字種が無い"))?.create_window();
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("作成の途中のウィンドウが無い"))?;
    // 手続きが WM_NCCREATE で WS_VSCROLL を外したかは、作り終えて初めて分かる。
    insets(Styles { style: window.style | style_bits::visibility(style), ex_style: window.ex_style }).map_err(|case| unsupported(api, case))?;
    window.life = Life::Alive;
    let mut steps = Vec::from_iter(tell_parent(ctx.dll(), hwnd, WM_CREATE, id));
    if style & WS_VISIBLE != 0 {
        steps.extend(show_steps(ctx.dll(), hwnd, parent, api)?);
    }
    seq::run(ctx, thread, steps, crate::dialog::children::done(ctx.dll(), parent, hwnd))
}

/// 子の手続きが作成を断った (`step` の WM_NCCREATE が 0、WM_CREATE が -1 を返した)。
///
/// # 契約
/// - 拒む: 子でないウィンドウ (Windows で測っていない) なら `End`。作成の途中のウィンドウが無ければ内部の不変条件の違反
/// - 後: 作成の引数を忘れて破棄の途中にし、WM_NCCREATE の後なら WM_NCDESTROY だけ、他は DestroyWindow と同じ順の始めを送る。壊し終えれば CreateWindowExA は 0 を返す (guest/childwin.golden の nocreate・refuse) @test(sake::guests childwin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 破棄の途中にした後で送り先が無いと分かる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, CreateStep) -> Result<Reply, End>)]
pub(crate) fn refused(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, step: CreateStep) -> Result<Reply, End> {
    crate::dialog::children::refusable(ctx.dll(), hwnd)?;
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("作成の途中のウィンドウが無い"))?;
    window.life = Life::Alive;
    ctx.dll_mut().creating.remove(&hwnd);
    match step {
        CreateStep::NcCreate => crate::destroy::abandon(ctx, hwnd, sake::win::step::MessageAnswer::short(0)),
        CreateStep::MinMax | CreateStep::NcCalcSize | CreateStep::Create | CreateStep::Size | CreateStep::Move => crate::destroy::start_destroy(ctx, hwnd, sake::win::step::MessageAnswer::short(0)),
    }
}
