//! ゲストのクラスの子のウィンドウ (WS_CHILD): CreateWindowExA と CreateWindowExW の続き、見えない親の中の表示・並べ替え・破棄の、子だけの規則。
//!
//! Windows 実機 (808) で測った順:
//!
//! - 作成 (guest/childwin.golden): 子へ WM_NCCREATE・WM_NCCALCSIZE・WM_CREATE・WM_SIZE・WM_MOVE (親のクライアントの左上からの位置)、親へ
//!   WM_PARENTNOTIFY (下の語は WM_CREATE、上の語は番号の下の 16 ビット、lParam は子)、WS_VISIBLE なら子へ WM_SHOWWINDOW (1)。最後の
//!   エラーは変えない。WM_NCCREATE が 0 を返せば WM_NCDESTROY だけを送って 0。WM_CREATE が -1 を返せば自分で壊すときと同じ順で壊して 0。
//! - 破棄 (guest/childwin.golden・childdlg.golden): WM_UAHDESTROYWINDOW、親へ WM_PARENTNOTIFY (下の語は WM_DESTROY)、WS_VISIBLE なら
//!   WM_SHOWWINDOW (0)、WM_DESTROY、WM_NCDESTROY。最後のエラーは変えない。親と一緒に壊すときは WM_DESTROY と WM_NCDESTROY だけ。
//! - 見えない親の中の ShowWindow(SW_SHOW) (guest/childdlg.golden): WM_SHOWWINDOW (1) だけを送って 0。二度目は何も送らずに 0x18。
//! - 見えない親の中の ShowWindow(SW_HIDE) (guest/childmove.golden・dlgchild.golden): WM_SHOWWINDOW (0) だけを送って 0x18。
//! - 見える親の中の表示と、見える子を隠すか壊すとき (guest/childseen.golden・childshow.golden): WM_SHOWWINDOW の後に、
//!   WM_WINDOWPOSCHANGING・描き直し ([`super::exposure`])・WM_WINDOWPOSCHANGED を送る。
//! - 並べ替え (guest/ownedtool.golden): WM_WINDOWPOSCHANGING と、並びが変わるときだけ WM_WINDOWPOSCHANGED。

use sake_user32_core::child::{Asked, Notice, notification};
use sake_user32_core::styles as style_bits;
use sake_geom::{Point, Size};
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake_user32_core::bar::{Inks, bordered_fills};
use super::syscolor::{Color, rgb};
use crate::seq::Words;
use sake::end::End;
use sake::win::api::unsupported;
use crate::then::UserThen;
use sake::win::callback::Arg;
use crate::create::CreateStep;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::{Reply, state};
use kome::ThreadId;
use crate::frame::WS_BORDER;
use super::api::{WM_CREATE, WM_DESTROY, WM_NCCREATE, WS_VISIBLE, send};
use super::defproc::WM_ERASEBKGND;
use super::create::{CreationClass, create_struct, creation_class, enlist};
use super::childpoint::WS_EX_TRANSPARENT;
use super::family::{WS_CHILD, WS_DISABLED};
use super::frame::Insets;
use super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::{Family, Hwnd, Life, Rect, Role, Window};

/// WM_PARENTNOTIFY。
pub(super) const WM_PARENTNOTIFY: u32 = 0x0210;
/// WM_SHOWWINDOW。
const WM_SHOWWINDOW: u32 = 0x0018;
/// WM_NCPAINT。
const WM_NCPAINT: u32 = 0x0085;
/// WS_CLIPSIBLINGS と WS_CLIPCHILDREN。
const WS_CLIP: u32 = 0x0600_0000;
/// WS_TABSTOP (枠を変えない。guest/qlieconf.golden の tabs)。
const WS_TABSTOP: u32 = 0x0001_0000;
/// WS_GROUP (枠を変えない。guest/sheetinit.golden のシートのタブ)。
const WS_GROUP: u32 = 0x0002_0000;
/// WS_VSCROLL。
pub(super) const WS_VSCROLL: u32 = 0x0020_0000;
/// WS_HSCROLL。
pub(super) const WS_HSCROLL: u32 = 0x0010_0000;
/// クラスごとの意味の様式 (下の 16 ビット)。
const CLASS_STYLES: u32 = 0x0000_FFFF;
/// WS_VSCROLL と WS_HSCROLL (WM_NCCALCSIZE の既定の処理が、枠の内側から棒の幅を除く)。
const WS_BARS: u32 = 0x0030_0000;
/// WS_EX_CLIENTEDGE・WS_EX_CONTROLPARENT。
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;
/// WS_EX_NOPARENTNOTIFY。
const WS_EX_NOPARENTNOTIFY: u32 = 0x0000_0004;
/// WS_EX_CLIENTEDGE の枠の幅 (SM_CXEDGE)。
const CLIENT_EDGE: i32 = 2;
/// 見せる WM_WINDOWPOSCHANGING の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW)。
const REVEAL_FLAGS: u32 = 0x0057;
/// 隠す WM_WINDOWPOSCHANGING の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW)。
const CONCEAL_FLAGS: u32 = 0x0097;
/// 位置も大きさも変わらない WM_WINDOWPOSCHANGED に足される旗。
const PLACED_FLAGS: u32 = seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// 測った様式 `style`・拡張の様式 `ex_style` の子の枠の幅。
///
/// # 契約
/// - 拒む: WS_BORDER と WS_EX_CLIENTEDGE を共に持つか、WS_CHILD の無いか、WS_VISIBLE・WS_DISABLED・WS_CLIPSIBLINGS・WS_CLIPCHILDREN・WS_TABSTOP・WS_GROUP・WS_BORDER・WS_VSCROLL・WS_HSCROLL・クラスの様式 (下の 16 ビット) の他の様式か、WS_VISIBLE と棒を共に持つ様式か、WS_EX_CLIENTEDGE・WS_EX_CONTROLPARENT・WS_EX_TRANSPARENT・WS_EX_NOPARENTNOTIFY の他の拡張の様式なら `ChildStyle`
/// - 後: WS_BORDER なら四辺に 1 の枠 (guest/childframe.golden)。四辺に、WS_EX_CLIENTEDGE なら 2 (guest/ownedtool.golden の first)、無ければ 0 (guest/childwin.golden、WS_TABSTOP は guest/childnest.golden、WS_GROUP は guest/sheetinit.golden)。棒の幅は含まない @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests ownedtool::the_default_host_matches_windows) @test(sake::guests sheetinit::the_default_host_matches_windows) @kani(user_child_insets)
pub(super) const fn insets(style: u32, ex_style: u32) -> Result<Insets, User32Case> {
    let styled = style & !(WS_VISIBLE | WS_DISABLED | WS_CLIP | WS_BARS | WS_TABSTOP | WS_GROUP | WS_BORDER | CLASS_STYLES) == WS_CHILD;
    let extended = ex_style & !(WS_EX_CLIENTEDGE | WS_EX_CONTROLPARENT | WS_EX_TRANSPARENT | WS_EX_NOPARENTNOTIFY) == 0;
    let bordered = style & WS_BORDER != 0;
    if !styled || !extended || style & WS_VISIBLE != 0 && style & WS_BARS != 0 || bordered && ex_style & WS_EX_CLIENTEDGE != 0 {
        return Err(User32Case::ChildStyle);
    }
    let edge = if ex_style & WS_EX_CLIENTEDGE != 0 { CLIENT_EDGE } else { 0 };
    let border = if bordered { 1 } else { 0 };
    Ok(Insets { border, top: border, edge })
}

/// 親への WM_PARENTNOTIFY の wParam ([`notification`])。
#[must_use]
pub(super) const fn notify(message: u32, id: u32) -> u32 {
    notification(Notice { message, id })
}

/// 親のクライアントの左上 `origin` からの位置と大きさ `[x, y, cx, cy]` の、画面の座標の長方形。
///
/// # 契約
/// - 拒む: [`sake_user32_core::child::placed`] の拒む値なら `ChildPlacement`
/// - 後: [`sake_user32_core::child::placed`] の長方形 @test(sake::guests childwin::the_default_host_matches_windows)
pub(super) fn placed((left, top): (i32, i32), [x, y, cx, cy]: [u32; 4]) -> Result<Rect, User32Case> {
    sake_user32_core::child::placed(Point { x: left, y: top }, Asked { x, y, cx, cy }).ok_or(User32Case::ChildPlacement)
}

/// 親への WM_PARENTNOTIFY の段。親が子のウィンドウでも、その上の先祖へは知らせない (guest/nestchild.golden)。
///
/// # 契約
/// - 拒む: 知らせを受ける親が無ければ `None` ([`told`])
/// - 後: 子 `child` の親に、`child` の `event` を [`notify`] の wParam で知らせる段 @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests childstyle::the_default_host_matches_windows)
fn tell_parent(user: &User, child: Hwnd, event: u32, id: u32) -> Option<Step> {
    let parent = user.windows.get(&child).and_then(|window| told(window.family, window.ex_style))?;
    Some(Step::Send(Send::values(parent, Words { message: WM_PARENTNOTIFY, wparam: notify(event, id), lparam: child.0 })))
}

/// 家族の位置が `family`、拡張の様式が `ex_style` のウィンドウの作成と破棄の WM_PARENTNOTIFY を受ける親。
///
/// # 契約
/// - 拒む: 子でないか、WS_EX_NOPARENTNOTIFY なら `None`
/// - 後: 子の親 @kani(user_child_tells)
const fn told(family: Family, ex_style: u32) -> Option<Hwnd> {
    match family {
        Family::Child { parent, .. } => {
            if ex_style & WS_EX_NOPARENTNOTIFY == 0 {
                Some(parent)
            } else {
                None
            }
        }
        Family::Owned { .. } | Family::Top => None,
    }
}

/// CreateWindowExA で WS_CHILD のウィンドウを作る親 `parent` のクライアントの左上。
///
/// # 契約
/// - 拒む: 無いウィンドウ・別のスレッドのウィンドウ・枠の無い子の他の作成の途中のウィンドウ (Windows で測っていない) ならその場合
/// - 後: 呼んだスレッドの、作り終えたウィンドウ (子でも、壊しかけでもよい) か、作成の途中の重なるウィンドウか枠の無い子のクライアントの左上 (WM_NCCALCSIZE の前の重なるウィンドウは (0, 0)) @test(sake::guests childwinw::the_default_host_matches_windows) @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests nestchild::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests webhost::the_default_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
fn parent_origin(user: &User, thread: ThreadId, parent: u32) -> Result<(i32, i32), User32Case> {
    let window = user.window(parent).ok_or(User32Case::MissingParent)?;
    if window.thread != thread {
        return Err(User32Case::OtherThreadParent);
    }
    match window.life {
        // 壊しかけの親の下にも作れる (Windows 実機 guest/destroynest.golden の `t/td/create t`)。木から外した親の下では [`create`] が断る。
        Life::Alive | Life::Destroying | Life::Freeing => Ok((window.client().left, window.client().top)),
        // 作成の途中の子 (WM_CREATE の間、guest/webhost.golden)。枠が無いので、クライアントの左上は手続きの前から決まっている。
        Life::Unborn | Life::Creating if !super::family::listed(window.family) && window.ex_style & WS_EX_CLIENTEDGE == 0 => Ok((window.client().left, window.client().top)),
        // 作成の途中の重なるウィンドウ (guest/childwinw.golden): WM_NCCREATE の間はクライアントが決まっておらず画面の左上、
        // 戻った後は WM_NCCALCSIZE の答えの左上。
        Life::Unborn if super::family::listed(window.family) => Ok((0, 0)),
        Life::Creating if super::family::listed(window.family) => Ok((window.client().left, window.client().top)),
        Life::Unborn | Life::Creating => Err(User32Case::ParentNotAlive),
    }
}

/// CreateWindowExA か CreateWindowExW (`encoding`) で、ゲストのクラスの子のウィンドウを作り始める。
///
/// # 契約
/// - 拒む: [`parent_origin`]・[`insets`]・[`placed`] の拒むもの、システムのクラス、メニューの名前のあるクラス、測っていないクラスのアイコンなら `End`。ウィンドウの番号が尽きれば `Limit`。クラスの名前を読めなければ access violation
/// - 後: 親が無ければ ERROR_INVALID_WINDOW_HANDLE、クラスが無ければ ERROR_CANNOT_FIND_WND_CLASS で 0。親が木から外れていれば、作ったウィンドウへ WM_NCDESTROY だけを送り、ERROR_INVALID_PARAMETER で 0 @test(sake::guests destroynest::the_default_host_matches_windows)。他は WS_VISIBLE をまだ立てない子を、親の子の並びの終わりに作成の途中として登録し、クラスのアイコンの最後のエラー ([`super::class::icon::window_begins`]) だけを書いて WM_NCCREATE を送る @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests childwinw::the_default_host_matches_windows) @test(sake::guests classicon::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — クラスのウィンドウの数を足した後で、ウィンドウの番号が尽きるか、手続きが無いと分かって止まる
/// - 順序: クラスの数を足してからウィンドウを登録し、その後で最初のメッセージを送る
#[flux_rs::spec(fn(&mut Ctx<User>, super::Encoding, [u32; 12]) -> Result<Reply, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, User>, encoding: super::Encoding, args: [u32; 12]) -> Result<Reply, End> {
    create_of(ctx, encoding, args, None)
}

/// [`create`] のうち、クラスを名前で引かず、登録済みのシステムのクラス `system` (アトム) で作る。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: [`create`] と同じ @test(sake::guests tabpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`create`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, super::Encoding, [u32; 12], Option<u16>) -> Result<Reply, End>)]
pub(super) fn create_of(ctx: &mut Ctx<'_, '_, User>, encoding: super::Encoding, args: [u32; 12], system: Option<u16>) -> Result<Reply, End> {
    let api = encoding.create_window();
    let thread = ctx.thread();
    let [ex_style, class_name, _title, style, x, y, cx, cy, parent, id, instance, _param] = args;
    let freeing = match super::api::window_or_fail(ctx, parent, 0)? {
        Ok(parent) => parent.life == Life::Freeing,
        Err(reply) => return Ok(reply),
    };
    let origin = parent_origin(ctx.dll(), thread, parent).map_err(|case| unsupported(api, case))?;
    // WS_VSCROLL は、ComboBox を引き継いだクラスの WM_NCCREATE が外す。外さないクラスの見える子は作り終える前に [`created`] が拒む。
    insets(style_bits::without_vscroll(style), ex_style).map_err(|case| unsupported(api, case))?;
    let rect = placed(origin, [x, y, cx, cy]).map_err(|case| unsupported(api, case))?;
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
    let entry_error = super::class::icon::window_begins(ctx.dll_mut(), api, atom)?;
    let (hwnd, proc_addr, extra) = enlist(ctx.dll_mut(), atom)?;
    let hidden_cues = ctx.dll().window(parent.0).is_some_and(|parent| parent.cues_hidden);
    let window = Window {
        atom,
        thread,
        proc_addr,
        style: style_bits::hidden(style),
        ex_style,
        instance,
        window: rect,
        seat: super::seat::Seat::default(),
        text: sake::text::Wide::default(),
        user_data: 0,
        extra: vec![0; sake::guest::host_len(extra)].into(),
        life: Life::Unborn,
        update: super::update::Update::default(),
        erase: false,
        unerased: false,
        size_pending: false,
        border: super::Border::Raw,
        ime_status_open: false,
        deactivations: 0,
        left: crate::Moves::default(),
        shutdown_reason: false,
        cues_hidden: hidden_cues,
        props: Vec::new(),
        menu: None,
        icons: super::caption::Icons::default(),
        system_menu: None,
        scroll: None,
        family: Family::Child { parent, id },
        children: Vec::new(),
        role: Role::Guest,
    };
    ctx.parts().1.deeds.mark(sake::win::companions::Deed::Window);
    let (user, surfaces, _) = super::needs::surfaces(ctx);
    user.open(surfaces, hwnd, window);
    // 木から外した親の下では、番号を取ったウィンドウへ WM_NCDESTROY だけが届く (Windows 実機 guest/destroynest.golden の `t/tz/create t`)。
    if freeing {
        ctx.set_last_error(WinError::INVALID_PARAMETER)?;
        return super::destroy::abandon(ctx, hwnd, 0);
    }
    user.windows.get_mut(parent).ok_or(state("子の親が無い"))?.children.push(hwnd);
    user.creating.insert(hwnd, args);
    if let Some(error) = entry_error {
        ctx.set_last_error(error)?;
    }
    send(ctx, hwnd, WM_NCCREATE, Arg::Value(0), Arg::Block(create_struct(&args)), UserThen::Create { hwnd, step: CreateStep::NcCreate }.then())
}

/// 子の WM_MOVE が戻った後: 子を生かし、親へ知らせ、WS_VISIBLE で作った子を見せる。
///
/// # 契約
/// - 拒む: 手続きが外さずに WS_VSCROLL の残った見える子 ([`insets`]) なら `ChildStyle`。作成の引数が無ければ内部の不変条件の違反
/// - 後: 子を生かして作成の引数を忘れ、親への WM_PARENTNOTIFY ([`tell_parent`]) と、WS_VISIBLE なら [`show_steps`] を送って子のハンドルを返す列を始める @test(sake::guests childwin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn created(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, parent: Hwnd, id: u32) -> Result<Reply, End> {
    let [_, _, _, style, _, _, _, _, _, _, _, _] = ctx.dll_mut().creating.remove(&hwnd).ok_or(state("作成の途中のウィンドウの引数が無い"))?;
    let api = ctx.dll().encoding(hwnd).ok_or(state("作ったウィンドウの文字種が無い"))?.create_window();
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("作成の途中のウィンドウが無い"))?;
    // 手続きが WM_NCCREATE で WS_VSCROLL を外したかは、作り終えて初めて分かる。
    insets(window.style | style_bits::visibility(style), window.ex_style).map_err(|case| unsupported(api, case))?;
    window.life = Life::Alive;
    let mut steps = Vec::from_iter(tell_parent(ctx.dll(), hwnd, WM_CREATE, id));
    if style & WS_VISIBLE != 0 {
        steps.extend(show_steps(ctx.dll(), hwnd, parent, api)?);
    }
    seq::run(ctx, thread, steps, Done::Value(hwnd.0))
}

/// 親 `parent` の子 `hwnd` を見せる段。
///
/// # 契約
/// - 拒む: 画面に見える親の中の透き通る子 (WS_EX_TRANSPARENT) なら `LayeredShownChild`、それ自身も子の見える WS_CLIPCHILDREN の親の中の、見える子孫のある子か、WS_CLIPSIBLINGS と WS_CLIPCHILDREN の揃わない子 (Windows で測っていない) なら `ChildInShownParent`。子か親が無ければ内部の不変条件の違反
/// - 後: 見えない親の中なら、WM_SHOWWINDOW (1) を送り WS_VISIBLE を立てる段 @test(sake::guests childdlg::the_default_host_matches_windows)。見える親の中なら、[`reveal_steps`] の段で、枠と背景は [`Drawing::under`] の時に描く @test(sake::guests childshow::the_default_host_matches_windows) @test(sake::guests childseen::the_default_host_matches_windows) @test(sake::guests clipmove::the_default_host_matches_windows)。それ自身も子の WS_CLIPCHILDREN の親の中なら、親は何も受け取らず、枠と背景をその場で描く @test(sake::guests sfxpress::the_default_host_matches_windows)
pub(super) fn show_steps(user: &User, hwnd: Hwnd, parent: Hwnd, api: &'static str) -> Result<Vec<Step>, End> {
    if !super::family::shown(user, parent) {
        return Ok(vec![Step::Send(Send::values(hwnd, Words { message: WM_SHOWWINDOW, wparam: 1, lparam: 0 })), Step::Effect(Effect::ShowChild(hwnd))]);
    }
    let above = user.window(parent.0).ok_or(state("子の親が無い"))?;
    let child = user.window(hwnd.0).ok_or(state("見せる子が無い"))?;
    if child.ex_style & WS_EX_TRANSPARENT != 0 {
        return Err(unsupported(api, User32Case::LayeredShownChild));
    }
    let spot = spot(user, hwnd)?;
    let drawing = Drawing::under(above.style);
    let nested = !super::family::listed(above.family);
    match drawing {
        Drawing::Later => return Ok(reveal_steps(hwnd, parent, spot, drawing)),
        Drawing::Now if nested && (child.style & WS_CLIP != WS_CLIP || !super::family::visible_descendants(user, hwnd).is_empty()) => {
            return Err(unsupported(api, User32Case::ChildInShownParent));
        }
        Drawing::Now if !nested => return Ok(reveal_steps(hwnd, parent, spot, drawing)),
        Drawing::Now => {}
    }
    let mut steps = vec![
        Step::Send(Send::values(hwnd, Words { message: WM_SHOWWINDOW, wparam: 1, lparam: 0 })),
        placing(hwnd, WM_WINDOWPOSCHANGING, [0; 4], REVEAL_FLAGS),
        Step::Effect(Effect::ShowChild(hwnd)),
    ];
    steps.extend(drawn_now(hwnd));
    steps.push(placing(hwnd, WM_WINDOWPOSCHANGED, spot.place, REVEAL_FLAGS | PLACED_FLAGS));
    steps.push(Step::Effect(Effect::Present(hwnd)));
    Ok(steps)
}

/// 見せた子 `hwnd` の枠と背景をその場で描く段。
///
/// # 契約
/// - 後: 子へ WM_NCPAINT、枠を描いた印、子へ WM_ERASEBKGND の段 @test(sake::guests mcivideo::the_default_host_matches_windows) @test(sake::guests sfxpress::the_default_host_matches_windows)
const fn drawn_now(hwnd: Hwnd) -> [Step; 3] {
    [frame_step(hwnd, Param::Value(1)), Step::Effect(Effect::Framed(hwnd)), erase(hwnd)]
}

/// ウィンドウ `hwnd` が WS_CLIPCHILDREN か。
///
/// # 契約
/// - 後: 無いウィンドウは偽。他は様式に WS_CLIPCHILDREN があれば真 @test(sake::guests sfxpress::the_default_host_matches_windows)
#[must_use]
pub(super) fn clips_children(user: &User, hwnd: Hwnd) -> bool {
    user.window(hwnd.0).is_some_and(|window| window.style & super::frame::WS_CLIPCHILDREN != 0)
}

/// 子の置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Spot {
    /// 長方形 (画面の座標)。
    pub rect: Rect,
    /// 親のクライアントの左上からの位置と大きさ。
    pub place: [i32; 4],
}

/// 子 `hwnd` の置き場所。
///
/// # 契約
/// - 拒む: 子か親が無ければ内部の不変条件の違反
/// - 後: 長方形と、親のクライアントの左上からの位置と大きさ @test(sake::guests childshow::the_default_host_matches_windows)
pub(super) fn spot(user: &User, hwnd: Hwnd) -> Result<Spot, End> {
    let window = user.window(hwnd.0).ok_or(state("子のウィンドウが無い"))?;
    let corner = super::family::relative(user, window.family, window.window).ok_or(state("子の親が無い"))?;
    let [_, _, width, height] = seq::position(window.window);
    Ok(Spot { rect: window.window, place: [corner.x, corner.y, width, height] })
}

/// 見せた子の枠と背景をいつ描くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Drawing {
    /// 見せる間 (guest/mcivideo.golden・clipmove.golden)。
    Now,
    /// 最初の WM_PAINT の処理 (guest/childshow.golden)。
    Later,
}

impl Drawing {
    /// 様式 `style` の見える親の中で見せた子の枠と背景をいつ描くか。子の下にも描く親では、親の WM_PAINT の後まで待つ。
    ///
    /// # 契約
    /// - 後: WS_CLIPCHILDREN の親なら見せる間、他は最初の WM_PAINT の処理 @kani(user_child_drawing) @test(sake::guests clipmove::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
    pub(super) const fn under(style: u32) -> Self {
        if style & super::frame::WS_CLIPCHILDREN != 0 { Self::Now } else { Self::Later }
    }
}

/// 見える親 `parent` の中で、`spot` にある子 `hwnd` を見せる段。
///
/// # 契約
/// - 後: 子へ WM_SHOWWINDOW (1)・WM_WINDOWPOSCHANGING、見せる、親へ WM_ERASEBKGND、`drawing` が `Now` なら子へ WM_NCPAINT と WM_ERASEBKGND、子へ WM_WINDOWPOSCHANGED、面をホストへ見せる段。親と子の更新の領域は残る @test(sake::guests mcivideo::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
pub(super) fn reveal_steps(hwnd: Hwnd, parent: Hwnd, spot: Spot, drawing: Drawing) -> Vec<Step> {
    let Spot { rect, place } = spot;
    let mut steps = vec![
        Step::Send(Send::values(hwnd, Words { message: WM_SHOWWINDOW, wparam: 1, lparam: 0 })),
        placing(hwnd, WM_WINDOWPOSCHANGING, [0; 4], REVEAL_FLAGS),
        Step::Effect(Effect::ShowChild(hwnd)),
        Step::Effect(Effect::Uncover { hwnd: parent, rect }),
        erase(parent),
    ];
    match drawing {
        Drawing::Now => steps.extend(drawn_now(hwnd)),
        Drawing::Later => {}
    }
    steps.extend([placing(hwnd, WM_WINDOWPOSCHANGED, place, REVEAL_FLAGS | PLACED_FLAGS), Step::Effect(Effect::Present(parent))]);
    steps
}

/// 枠を描き直す範囲が `region` の WM_NCPAINT の段 (全体は 1)。
///
/// # 契約
/// - 後: `hwnd` へ、結果を使わない WM_NCPAINT を送る段 @test(sake::guests childshow::the_default_host_matches_windows)
pub(super) const fn frame_step(hwnd: Hwnd, region: Param) -> Step {
    Step::Send(Send { hwnd, message: WM_NCPAINT, wparam: region, lparam: Param::Value(0), check: Check::Nothing })
}

/// 見える親 `parent` の中で、`spot` にある見える子 `hwnd` を隠す段。
///
/// # 契約
/// - 後: 子へ WM_SHOWWINDOW (0)・WM_WINDOWPOSCHANGING、隠す、親へ WM_ERASEBKGND、子へ WM_WINDOWPOSCHANGED、面をホストへ見せる段。親の更新の領域は残る @test(sake::guests mcivideo::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
pub(super) fn conceal_steps(hwnd: Hwnd, parent: Hwnd, spot: Spot) -> Vec<Step> {
    let Spot { rect, place } = spot;
    vec![
        Step::Send(Send::values(hwnd, Words { message: WM_SHOWWINDOW, wparam: 0, lparam: 0 })),
        placing(hwnd, WM_WINDOWPOSCHANGING, [0; 4], CONCEAL_FLAGS),
        Step::Effect(Effect::HideChild(hwnd)),
        Step::Effect(Effect::Uncover { hwnd: parent, rect }),
        erase(parent),
        placing(hwnd, WM_WINDOWPOSCHANGED, place, CONCEAL_FLAGS | PLACED_FLAGS),
        Step::Effect(Effect::Present(parent)),
    ]
}

/// 後ろの窓が 0 の WINDOWPOS のメッセージの段。
///
/// # 契約
/// - 後: `hwnd` へ、位置と大きさ `rect`・旗 `flags` の WINDOWPOS を指す `message` を送る段 @test(sake::guests mcivideo::the_default_host_matches_windows)
const fn placing(hwnd: Hwnd, message: u32, rect: [i32; 4], flags: u32) -> Step {
    Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd, after: 0, rect, flags }), check: Check::Nothing })
}

/// 更新の領域だけへ描く DC の WM_ERASEBKGND の段。
///
/// # 契約
/// - 後: `hwnd` へ WM_ERASEBKGND を送り、消去の求めを済ませる段 @test(sake::guests mcivideo::the_default_host_matches_windows)
pub(super) const fn erase(hwnd: Hwnd) -> Step {
    Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) })
}

/// 子の手続きが作成を断った (`step` の WM_NCCREATE が 0、WM_CREATE が -1 を返した)。
///
/// # 契約
/// - 拒む: 子でないウィンドウ (Windows で測っていない) なら `End`。作成の途中のウィンドウが無ければ内部の不変条件の違反
/// - 後: 作成の引数を忘れて破棄の途中にし、WM_NCCREATE の後なら WM_NCDESTROY だけ、他は DestroyWindow と同じ順の始めを送る。壊し終えれば CreateWindowExA は 0 を返す (guest/childwin.golden の nocreate・refuse) @test(sake::guests childwin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 破棄の途中にした後で送り先が無いと分かる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, CreateStep) -> Result<Reply, End>)]
pub(super) fn refused(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, step: CreateStep) -> Result<Reply, End> {
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("作成の途中のウィンドウが無い"))?;
    if super::family::listed(window.family) {
        return Err(unsupported("CreateWindowExA", User32Case::CreateRefused));
    }
    window.life = Life::Alive;
    ctx.dll_mut().creating.remove(&hwnd);
    match step {
        CreateStep::NcCreate => super::destroy::abandon(ctx, hwnd, 0),
        CreateStep::MinMax | CreateStep::NcCalcSize | CreateStep::Create | CreateStep::Size | CreateStep::Move => super::destroy::start_destroy(ctx, hwnd, 0),
    }
}

/// 自分で壊す子の WM_UAHDESTROYWINDOW が戻った後に送る列: 親へ知らせ、WS_VISIBLE の子を隠す。見える親の中のボタンと Static は、隠す代わりに親を描き直す。
///
/// # 契約
/// - 拒む: [`hide_steps`] の拒む形か、フォーカスのある WS_VISIBLE の無い子 (Windows で測っていない) なら `End`
/// - 後: 親への WM_PARENTNOTIFY (WM_DESTROY、[`tell_parent`]) と、WS_VISIBLE なら [`hide_steps`] @test(sake::guests childdlg::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)。見える親の中の WS_VISIBLE のボタンと Static は、親を消し直す列 ([`super::control::hide::change_shown`]) @test(sake::guests shownctl::the_default_host_matches_windows)
pub(super) fn leave_steps(user: &User, hwnd: Hwnd, parent: Hwnd, id: u32) -> Result<Vec<Step>, End> {
    let mut steps = Vec::from_iter(tell_parent(user, hwnd, WM_DESTROY, id));
    if let Some((_, repaint)) = super::control::hide::change_shown(user, hwnd, false) {
        // 見える親の中のボタンと Static は、手続きへ何も送らず親を描き直す (Windows 実機 guest/shownctl.golden の destroy)。
        steps.extend(repaint);
    } else if user.window(hwnd.0).is_some_and(super::Window::visible) {
        steps.extend(hide_steps(user, hwnd, parent, "DestroyWindow")?);
    } else if focused(user, hwnd) {
        return Err(unsupported("DestroyWindow", User32Case::DestroyHiddenFocus));
    }
    Ok(steps)
}

/// ShowWindow(SW_SHOW) で、隠れたゲストのクラスの子 `hwnd` を親 `parent` の中で見せる。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: [`show_steps`] を送って 0 (前は隠れていた) を返す列を始める。最後のエラーは変えない @test(sake::guests childdlg::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd) -> Result<Reply, End>)]
pub(super) fn show(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd) -> Result<Reply, End> {
    let steps = show_steps(ctx.dll(), hwnd, parent, "ShowWindow")?;
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// ShowWindow(SW_HIDE) で、親 `parent` の中の WS_VISIBLE のゲストのクラスの子 `hwnd` を隠す。
///
/// # 契約
/// - 拒む: [`hide_steps`] の拒む形なら `End`
/// - 後: WM_SHOWWINDOW (0) を送り、WS_VISIBLE を下ろして 0x18 (前は WS_VISIBLE だった) を返す列を始める。最後のエラーは、フォーカスを移すときだけ 0 にする @test(sake::guests childmove::the_default_host_matches_windows) @test(sake::guests dlgchild::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd) -> Result<Reply, End>)]
pub(super) fn hide(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd) -> Result<Reply, End> {
    let thread = ctx.thread();
    let steps = hide_steps(ctx.dll(), hwnd, parent, "ShowWindow")?;
    seq::run(ctx, thread, steps, Done::Value(super::input::api::WAS_VISIBLE))
}

/// 親 `parent` の子 `hwnd` を隠す段。
///
/// # 契約
/// - 拒む: 見える子の中にフォーカスがあれば (Windows で測っていない) `ChildInShownParent`。子か親が無ければ内部の不変条件の違反
/// - 後: WM_SHOWWINDOW (0) を送り、WS_VISIBLE を下ろす段。見えていれば、親が WS_CLIPCHILDREN でも [`conceal_steps`] (guest/mcivideo.golden の hide)。見えていなくて `hwnd` 自身にフォーカスがあれば親へ移す段を足す (子孫にあるフォーカスは残る。guest/childnest.golden の inner.hidden・child.hidden.focused) @test(sake::guests childmove::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests childseen::the_default_host_matches_windows)
fn hide_steps(user: &User, hwnd: Hwnd, parent: Hwnd, api: &'static str) -> Result<Vec<Step>, End> {
    if !super::family::shown(user, hwnd) {
        let mut steps = vec![Step::Send(Send::values(hwnd, Words { message: WM_SHOWWINDOW, wparam: 0, lparam: 0 })), Step::Effect(Effect::HideChild(hwnd))];
        if focused(user, hwnd) {
            steps.push(Step::Focus(parent));
        }
        return Ok(steps);
    }
    if super::family::holds_focus(user, hwnd) {
        return Err(unsupported(api, User32Case::ChildInShownParent));
    }
    Ok(conceal_steps(hwnd, parent, spot(user, hwnd)?))
}

/// `hwnd` 自身に、そのスレッドのフォーカスがあるか。
///
/// # 契約
/// - 後: ウィンドウのスレッドの待ち行列のフォーカスが `hwnd` なら真 @test(sake::guests childnest::the_default_host_matches_windows)
#[must_use]
pub(super) fn focused(user: &User, hwnd: Hwnd) -> bool {
    user.window(hwnd.0).and_then(|window| user.queues.get(&window.thread)).is_some_and(|queue| queue.focus.hwnd() == Some(hwnd))
}

pub mod arrange;
pub(super) mod shift;
#[cfg(kani)]
mod proofs;

/// WM_PAINT の始めに、見せてから枠を描いていないウィンドウ `hwnd` へ送る WM_NCPAINT の段。描いたことにする。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反と、[`super::exposure::frame_region`] の拒むもの
/// - 後: 枠を描いていなければ更新の領域の段、他は無い @test(sake::guests sheetshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描いたことにした後で領域を作れずに止まる
pub(crate) fn unframed_step(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Option<Step>, End> {
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(sake::win::state("描くウィンドウが無い"))?;
    if !window.border.painted() {
        return Ok(None);
    }
    let update = window.update.clone();
    let region = super::exposure::frame_region(ctx, hwnd, &update)?;
    Ok(Some(frame_step(hwnd, region)))
}

/// 自分の縁か棒を描く子か: 見えるゲストのクラスの子で、WS_BORDER か棒の様式を持つもの。
///
/// # 契約
/// - 後: 上の形なら真 @test(sake::guests childframe::the_default_host_matches_windows)
pub(super) const fn framed_itself(window: &super::Window) -> bool {
    matches!(window.family, Family::Child { .. }) && matches!(window.role, super::Role::Guest) && window.visible() && (window.style & WS_BORDER != 0 || window.style & WS_BARS != 0)
}

/// [`framed_itself`] の子の WM_NCPAINT の既定の処理: 親の面に縁と横の棒を描く。
///
/// # 契約
/// - 拒む: WS_BORDER と WS_HSCROLL の両方だけでない様式、横の範囲を置いていないか最小か位置が 0 でない棒なら `End`
/// - 後: ウィンドウの長方形のうちクライアントの外を描き、0 @test(sake::guests childframe::the_default_host_matches_windows)
pub(super) fn paint_frame(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("枠を描く子が無い"))?;
    let measured = window.style & WS_BORDER != 0 && window.style & WS_HSCROLL != 0 && window.style & WS_VSCROLL == 0;
    let range = super::scroll::held_across(window).filter(|_| measured).ok_or(unsupported(api, User32Case::UnmeasuredStyleFrame))?;
    let (width, height) = window.window.size();
    let at = super::family::relative(ctx.dll(), window.family, window.window).ok_or(state("枠を描く子の親が無い"))?;
    let whole = Area::at(Point { x: i64::from(at.x), y: i64::from(at.y) }, Size { width: i64::from(width), height: i64::from(height) });
    let inks = Inks { frame: rgb(Color::WindowFrame), window: rgb(Color::Window) };
    let fills = bordered_fills(whole, range, inks).ok_or(unsupported(api, User32Case::UnmeasuredStyleFrame))?;
    let ops: Vec<Op> = fills.into_iter().map(|(area, color)| Op::Fill(area, color)).collect();
    let dc = super::needs::frame_dc(ctx, hwnd, whole)?;
    super::needs::draw_look(ctx, dc, &ops)?;
    super::needs::discard_dc(ctx, dc);
    super::needs::present(ctx, hwnd);
    Ok(Reply::Return(0))
}
