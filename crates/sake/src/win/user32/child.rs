//! ゲストのクラスの子のウィンドウ (WS_CHILD): CreateWindowExA の続き、見えない親の中の表示・並べ替え・破棄の、子だけの規則。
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

use crate::end::End;
use crate::win::api::{TRUE, unsupported};
use crate::win::callback::{Arg, CreateStep, DestroyStep, Then};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::{Reply, state};
use kome::ThreadId;
use super::api::{WM_CREATE, WM_DESTROY, WM_NCCREATE, WM_NCDESTROY, WS_VISIBLE, send};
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
/// WS_VSCROLL。
pub(super) const WS_VSCROLL: u32 = 0x0020_0000;
/// クラスごとの意味の様式 (下の 16 ビット)。
const CLASS_STYLES: u32 = 0x0000_FFFF;
/// WS_EX_CLIENTEDGE・WS_EX_CONTROLPARENT。
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;
/// WS_EX_NOPARENTNOTIFY。
const WS_EX_NOPARENTNOTIFY: u32 = 0x0000_0004;
/// WS_EX_CLIENTEDGE の枠の幅 (SM_CXEDGE)。
const CLIENT_EDGE: i32 = 2;
/// CW_USEDEFAULT。
const CW_USEDEFAULT: u32 = 0x8000_0000;
/// 並べ替える SetWindowPos の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE)。
const REORDER_FLAGS: u32 = 0x0013;
/// 並びの変わった WM_WINDOWPOSCHANGED の旗 (REORDER_FLAGS に SWP_NOREDRAW・SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE。guest/ownedtool.golden)。
const REORDERED_FLAGS: u32 = REORDER_FLAGS | 0x0008 | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// 見せる WM_WINDOWPOSCHANGING の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW)。
const REVEAL_FLAGS: u32 = 0x0057;
/// 隠す WM_WINDOWPOSCHANGING の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW)。
const CONCEAL_FLAGS: u32 = 0x0097;
/// 位置も大きさも変わらない WM_WINDOWPOSCHANGED に足される旗。
const PLACED_FLAGS: u32 = seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// 兄弟の並びの端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// 上 (HWND_TOP)。
    Top,
    /// 下 (HWND_BOTTOM)。
    Bottom,
}

/// 測った様式 `style`・拡張の様式 `ex_style` の子の枠の幅。
///
/// # 契約
/// - 拒む: WS_CHILD の無いか、WS_VISIBLE・WS_DISABLED・WS_CLIPSIBLINGS・WS_CLIPCHILDREN・WS_TABSTOP・クラスの様式 (下の 16 ビット) の他の様式か、WS_EX_CLIENTEDGE・WS_EX_CONTROLPARENT・WS_EX_TRANSPARENT・WS_EX_NOPARENTNOTIFY の他の拡張の様式なら `ChildStyle`
/// - 後: 四辺に、WS_EX_CLIENTEDGE なら 2 (guest/ownedtool.golden の first)、無ければ 0 (guest/childwin.golden、WS_TABSTOP は guest/childnest.golden) @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests ownedtool::the_default_host_matches_windows) @kani(user_child_insets)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Result<Insets, User32Case>)]
pub(super) const fn insets(style: u32, ex_style: u32) -> Result<Insets, User32Case> {
    if style & !(WS_VISIBLE | WS_DISABLED | WS_CLIP | WS_TABSTOP | CLASS_STYLES) != WS_CHILD || ex_style & !(WS_EX_CLIENTEDGE | WS_EX_CONTROLPARENT | WS_EX_TRANSPARENT | WS_EX_NOPARENTNOTIFY) != 0 {
        return Err(User32Case::ChildStyle);
    }
    let edge = if ex_style & WS_EX_CLIENTEDGE != 0 { CLIENT_EDGE } else { 0 };
    Ok(Insets { border: 0, top: 0, edge })
}

/// 親のクライアントの左上 `origin` からの位置と大きさ `[x, y, cx, cy]` の、画面の座標の長方形。
///
/// # 契約
/// - 拒む: 負か CW_USEDEFAULT の大きさか、CW_USEDEFAULT の位置 (Windows で測っていない) なら `ChildPlacement`
/// - 後: 左上は `origin` に (x, y) を足した点 (32 ビットで回る)、大きさは (cx, cy) @test(sake::guests childwin::the_default_host_matches_windows) @kani(user_child_rect)
///
/// 篩型で絞らない: 位置と大きさはどの値でも (足すだけ)
#[flux_rs::spec(fn((i32, i32), [u32; 4]) -> Result<Rect, User32Case>)]
pub(super) const fn placed((left, top): (i32, i32), [x, y, cx, cy]: [u32; 4]) -> Result<Rect, User32Case> {
    if cx.cast_signed() < 0 || cy.cast_signed() < 0 || x == CW_USEDEFAULT || y == CW_USEDEFAULT {
        return Err(User32Case::ChildPlacement);
    }
    let left = left.wrapping_add(x.cast_signed());
    let top = top.wrapping_add(y.cast_signed());
    Ok(Rect { left, top, right: left.wrapping_add(cx.cast_signed()), bottom: top.wrapping_add(cy.cast_signed()) })
}

/// 親への WM_PARENTNOTIFY の wParam: 下の語は知らせ `event` (WM_CREATE か WM_DESTROY)、上の語は番号 `id` の下の 16 ビット。
///
/// # 契約
/// - 後: 上の語 (guest/childwin.golden の third: 番号 0x12345 は 0x2345) @test(sake::guests childwin::the_default_host_matches_windows) @kani(user_child_notify)
///
/// 篩型で絞らない: 番号はどの値でも (ビットを並べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> u32)]
pub(super) const fn notify(event: u32, id: u32) -> u32 {
    id << 16 | event & 0xFFFF
}

/// 親への WM_PARENTNOTIFY の段 (親の親へは送らない)。
///
/// # 契約
/// - 拒む: 知らせを受ける親が無ければ `None` ([`told`])
/// - 後: 子 `child` の親に、`child` の `event` を [`notify`] の wParam で知らせる段 @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests childstyle::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&User, Hwnd, u32, u32) -> Option<Step>)]
fn tell_parent(user: &User, child: Hwnd, event: u32, id: u32) -> Option<Step> {
    let parent = user.windows.get(&child).and_then(|window| told(window.family, window.ex_style))?;
    Some(Step::Send(Send::values(parent, WM_PARENTNOTIFY, notify(event, id), child.0)))
}

/// 家族の位置が `family`、拡張の様式が `ex_style` のウィンドウの作成と破棄の WM_PARENTNOTIFY を受ける親。
///
/// # 契約
/// - 拒む: 子でないか、WS_EX_NOPARENTNOTIFY なら `None`
/// - 後: 子の親 @kani(user_child_tells)
///
/// 篩型で絞らない: 番号と様式はどの値でも (写すだけ)
#[flux_rs::spec(fn(Family, u32) -> Option<Hwnd>)]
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
/// - 拒む: 無いウィンドウ・別のスレッドのウィンドウ・破棄の途中のウィンドウ・枠の無い子の他の作成の途中のウィンドウ (Windows で測っていない) ならその場合
/// - 後: 呼んだスレッドの、生きたウィンドウ (子でもよい) か、作成の途中の枠の無い子のクライアントの左上 @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests webhost::the_default_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, ThreadId, u32) -> Result<(i32, i32), User32Case>)]
fn parent_origin(user: &User, thread: ThreadId, parent: u32) -> Result<(i32, i32), User32Case> {
    let window = user.window(parent).ok_or(User32Case::MissingParent)?;
    if window.thread != thread {
        return Err(User32Case::OtherThreadParent);
    }
    match window.life {
        Life::Alive => Ok((window.client.left, window.client.top)),
        // 作成の途中の子 (WM_CREATE の間、guest/webhost.golden)。枠が無いので、クライアントの左上は手続きの前から決まっている。
        Life::Creating if !super::family::listed(window.family) && window.ex_style & WS_EX_CLIENTEDGE == 0 => Ok((window.client.left, window.client.top)),
        Life::Creating | Life::Destroying | Life::DestroyingWithOwner => Err(User32Case::ParentNotAlive),
    }
}

/// CreateWindowExA で、ゲストのクラスの子のウィンドウを作り始める。
///
/// # 契約
/// - 拒む: [`parent_origin`]・[`insets`]・[`placed`] の拒むもの、システムのクラス、メニューの名前のあるクラス、測っていないクラスのアイコンなら `End`。ウィンドウの番号が尽きれば `Limit`。クラスの名前を読めなければ access violation
/// - 後: クラスが無ければ ERROR_CANNOT_FIND_WND_CLASS で 0。他は WS_VISIBLE をまだ立てない子を、親の子の並びの終わりに作成の途中として登録し、クラスのアイコンの最後のエラー ([`super::winicon::icon_entry`]) だけを書いて WM_NCCREATE を送る @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests classicon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — クラスのウィンドウの数を足した後で、ウィンドウの番号が尽きるか、手続きが無いと分かって止まる
/// - 順序: クラスの数を足してからウィンドウを登録し、その後で最初のメッセージを送る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 12]) -> Result<Reply, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, User>, args: [u32; 12]) -> Result<Reply, End> {
    const API: &str = "CreateWindowExA";
    let thread = ctx.thread();
    let [ex_style, class_name, _title, style, x, y, cx, cy, parent, id, instance, _param] = args;
    let origin = parent_origin(ctx.dll(), thread, parent).map_err(|case| unsupported(API, case))?;
    // WS_VSCROLL は、ComboBox を引き継いだクラスの WM_NCCREATE が外す。外さないクラスは作り終える前に [`created`] が拒む。
    insets(style & !WS_VSCROLL, ex_style).map_err(|case| unsupported(API, case))?;
    let rect = placed(origin, [x, y, cx, cy]).map_err(|case| unsupported(API, case))?;
    let parent = Hwnd(parent);
    let atom = match creation_class(ctx, super::Encoding::Ansi, class_name, instance)? {
        Ok(CreationClass::Guest(atom)) => atom,
        Ok(CreationClass::System(_)) => return Err(unsupported(API, User32Case::ChildClassSystem)),
        Ok(CreationClass::Missing) => return ctx.fail(WinError::CANNOT_FIND_WND_CLASS, 0),
        Err(reply) => return Ok(reply),
    };
    let class = ctx.dll().local.classes.get(&atom).ok_or(state("引いたクラスが無い"))?;
    let used = class.windows.ever();
    if class.menu_name.is_some() {
        return Err(unsupported(API, User32Case::ChildClassMenu));
    }
    let entry_error = super::winicon::icon_entry(ctx, API, atom, used)?;
    let (hwnd, proc_addr, extra) = enlist(ctx.dll_mut(), atom)?;
    let window = Window {
        atom,
        thread,
        proc_addr,
        style: style & !WS_VISIBLE,
        ex_style,
        instance,
        window: rect,
        client: rect,
        text: crate::text::Wide::default(),
        user_data: 0,
        extra: vec![0; crate::guest::host_len(extra)].into(),
        life: Life::Creating,
        visible: false,
        update: super::update::Update::default(),
        erase: false,
        unerased: false,
        canvas: super::canvas::Canvas::default(),
        drawn: super::canvas::Drawn::default(),
        size_pending: false,
        border: super::Border::Raw,
        caption_icons_asked: false,
        ime_status_open: false,
        deactivations: 0,
        shutdown_reason: false,
        props: Vec::new(),
        menu: None,
        title_icons: super::title_icons::TitleIcons::default(),
        system_menu: None,
        scroll: None,
        family: Family::Child { parent, id },
        children: Vec::new(),
        role: Role::Guest,
    };
    ctx.parts().1.deeds.mark(crate::win::companions::Deed::Window);
    let user = ctx.dll_mut();
    user.windows.insert(hwnd, window);
    user.windows.get_mut(&parent).ok_or(state("子の親が無い"))?.children.push(hwnd);
    user.creating.insert(hwnd, args);
    if let Some(error) = entry_error {
        ctx.set_last_error(error)?;
    }
    send(ctx, hwnd, WM_NCCREATE, Arg::Value(0), Arg::Block(create_struct(&args)), Then::Create { hwnd, step: CreateStep::NcCreate })
}

/// 子の WM_MOVE が戻った後: 子を生かし、親へ知らせ、WS_VISIBLE で作った子を見せる。
///
/// # 契約
/// - 拒む: 手続きが外さずに WS_VSCROLL の残った子 (Windows で測っていない) なら `End`。作成の引数が無ければ内部の不変条件の違反
/// - 後: 子を生かして作成の引数を忘れ、親への WM_PARENTNOTIFY ([`tell_parent`]) と、WS_VISIBLE なら [`show_steps`] を送って子のハンドルを返す列を始める @test(sake::guests childwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 子を生かした後で列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn created(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, parent: Hwnd, id: u32) -> Result<Reply, End> {
    let [_, _, _, style, _, _, _, _, _, _, _, _] = ctx.dll_mut().creating.remove(&hwnd).ok_or(state("作成の途中のウィンドウの引数が無い"))?;
    let window = ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("作成の途中のウィンドウが無い"))?;
    if window.style & WS_VSCROLL != 0 {
        return Err(unsupported("CreateWindowExA", User32Case::ChildStyle));
    }
    window.life = Life::Alive;
    let mut steps = Vec::from_iter(tell_parent(ctx.dll(), hwnd, WM_CREATE, id));
    if style & WS_VISIBLE != 0 {
        steps.extend(show_steps(ctx.dll(), hwnd, parent, "CreateWindowExA")?);
    }
    seq::run(ctx, thread, steps, Done::Value(hwnd.0))
}

/// 親 `parent` の子 `hwnd` を見せる段。
///
/// # 契約
/// - 拒む: 画面に見える親の中の透き通る子 (WS_EX_TRANSPARENT) なら `LayeredShownChild`、それ自身も子の見える WS_CLIPCHILDREN の親の中の、見える子孫のある子か、WS_CLIPSIBLINGS と WS_CLIPCHILDREN の揃わない子 (Windows で測っていない) なら `ChildInShownParent`。子か親が無ければ内部の不変条件の違反
/// - 後: 見えない親の中なら、WM_SHOWWINDOW (1) を送り WS_VISIBLE を立てる段 @test(sake::guests childdlg::the_default_host_matches_windows)。見える親の中なら、[`reveal_steps`] の段で、枠と背景は [`Drawing::under`] の時に描く @test(sake::guests childshow::the_default_host_matches_windows) @test(sake::guests childseen::the_default_host_matches_windows) @test(sake::guests clipmove::the_default_host_matches_windows)。それ自身も子の WS_CLIPCHILDREN の親の中なら、親は何も受け取らず、枠と背景をその場で描く @test(sake::guests sfxpress::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&User, Hwnd, Hwnd, &str) -> Result<Vec<Step>, End>)]
fn show_steps(user: &User, hwnd: Hwnd, parent: Hwnd, api: &'static str) -> Result<Vec<Step>, End> {
    if !super::family::shown(user, parent) {
        return Ok(vec![Step::Send(Send::values(hwnd, WM_SHOWWINDOW, 1, 0)), Step::Effect(Effect::ShowChild(hwnd))]);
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
        Step::Send(Send::values(hwnd, WM_SHOWWINDOW, 1, 0)),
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
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd) -> [Step; 3])]
const fn drawn_now(hwnd: Hwnd) -> [Step; 3] {
    [frame_step(hwnd, Param::Value(1)), Step::Effect(Effect::Framed(hwnd)), erase(hwnd)]
}

/// ウィンドウ `hwnd` が WS_CLIPCHILDREN か。
///
/// # 契約
/// - 後: 無いウィンドウは偽。他は様式に WS_CLIPCHILDREN があれば真 @test(sake::guests sfxpress::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(&User, Hwnd) -> bool)]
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
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<Spot, End>)]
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
    ///
    /// 篩型で絞らない: 様式はどのビットでも (一つのビットを見るだけ)
    #[flux_rs::spec(fn(u32) -> Self)]
    pub(super) const fn under(style: u32) -> Self {
        if style & super::frame::WS_CLIPCHILDREN != 0 { Self::Now } else { Self::Later }
    }
}

/// 見える親 `parent` の中で、`spot` にある子 `hwnd` を見せる段。
///
/// # 契約
/// - 後: 子へ WM_SHOWWINDOW (1)・WM_WINDOWPOSCHANGING、見せる、親へ WM_ERASEBKGND、`drawing` が `Now` なら子へ WM_NCPAINT と WM_ERASEBKGND、子へ WM_WINDOWPOSCHANGED、面をホストへ見せる段。親と子の更新の領域は残る @test(sake::guests mcivideo::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と長方形はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Hwnd, Spot, Drawing) -> Vec<Step>)]
pub(super) fn reveal_steps(hwnd: Hwnd, parent: Hwnd, spot: Spot, drawing: Drawing) -> Vec<Step> {
    let Spot { rect, place } = spot;
    let mut steps = vec![
        Step::Send(Send::values(hwnd, WM_SHOWWINDOW, 1, 0)),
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
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Param) -> Step)]
pub(super) const fn frame_step(hwnd: Hwnd, region: Param) -> Step {
    Step::Send(Send { hwnd, message: WM_NCPAINT, wparam: region, lparam: Param::Value(0), check: Check::Nothing })
}

/// 見える親 `parent` の中で、`spot` にある見える子 `hwnd` を隠す段。
///
/// # 契約
/// - 後: 子へ WM_SHOWWINDOW (0)・WM_WINDOWPOSCHANGING、隠す、親へ WM_ERASEBKGND、子へ WM_WINDOWPOSCHANGED、面をホストへ見せる段。親の更新の領域は残る @test(sake::guests mcivideo::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と長方形はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Hwnd, Spot) -> Vec<Step>)]
pub(super) fn conceal_steps(hwnd: Hwnd, parent: Hwnd, spot: Spot) -> Vec<Step> {
    let Spot { rect, place } = spot;
    vec![
        Step::Send(Send::values(hwnd, WM_SHOWWINDOW, 0, 0)),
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
///
/// 篩型で絞らない: 番号と位置はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, u32, [i32; 4], u32) -> Step)]
const fn placing(hwnd: Hwnd, message: u32, rect: [i32; 4], flags: u32) -> Step {
    Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd, after: 0, rect, flags }), check: Check::Nothing })
}

/// 更新の領域だけへ描く DC の WM_ERASEBKGND の段。
///
/// # 契約
/// - 後: `hwnd` へ WM_ERASEBKGND を送り、消去の求めを済ませる段 @test(sake::guests mcivideo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd) -> Step)]
pub(super) const fn erase(hwnd: Hwnd) -> Step {
    Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) })
}

/// 子の手続きが作成を断った (`step` の WM_NCCREATE が 0、WM_CREATE が -1 を返した)。
///
/// # 契約
/// - 拒む: 子でないウィンドウ (Windows で測っていない) なら `End`。作成の途中のウィンドウが無ければ内部の不変条件の違反
/// - 後: 作成の引数を忘れて破棄の途中にし、WM_NCCREATE の後なら WM_NCDESTROY だけ、他は DestroyWindow と同じ順の始めを送る。壊し終えれば CreateWindowExA は 0 を返す (guest/childwin.golden の nocreate・refuse) @test(sake::guests childwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 破棄の途中にした後で送り先が無いと分かる
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, CreateStep) -> Result<Reply, End>)]
pub(super) fn refused(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, step: CreateStep) -> Result<Reply, End> {
    let window = ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("作成の途中のウィンドウが無い"))?;
    if super::family::listed(window.family) {
        return Err(unsupported("CreateWindowExA", User32Case::CreateRefused));
    }
    window.life = Life::Destroying;
    ctx.dll_mut().creating.remove(&hwnd);
    match step {
        CreateStep::NcCreate => send(ctx, hwnd, WM_NCDESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::NcDestroy, done: 0 }),
        CreateStep::MinMax | CreateStep::NcCalcSize | CreateStep::Create | CreateStep::Size | CreateStep::Move => super::destroy::start_destroy(ctx, hwnd, 0),
    }
}

/// 自分で壊す子の WM_UAHDESTROYWINDOW が戻った後: 親へ知らせ、WS_VISIBLE の子を隠してから、破棄を続ける。
///
/// # 契約
/// - 拒む: [`hide_steps`] の拒む形か、フォーカスのある WS_VISIBLE の無い子 (Windows で測っていない) なら `End`
/// - 後: 親への WM_PARENTNOTIFY (WM_DESTROY、[`tell_parent`]) と、WS_VISIBLE なら [`hide_steps`] を送り、WM_DESTROY へ続ける列を始める @test(sake::guests childdlg::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, (Hwnd, u32), u32) -> Result<Reply, End>)]
pub(super) fn leave(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, (parent, id): (Hwnd, u32), done: u32) -> Result<Reply, End> {
    let mut steps = Vec::from_iter(tell_parent(ctx.dll(), hwnd, WM_DESTROY, id));
    if ctx.dll().window(hwnd.0).is_some_and(|window| window.visible) {
        steps.extend(hide_steps(ctx.dll(), hwnd, parent, "DestroyWindow")?);
    } else if focused(ctx.dll(), hwnd) {
        return Err(unsupported("DestroyWindow", User32Case::DestroyHiddenFocus));
    }
    seq::run(ctx, thread, steps, Done::Destroy { hwnd, done })
}

/// ShowWindow(SW_SHOW) で、隠れたゲストのクラスの子 `hwnd` を親 `parent` の中で見せる。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: [`show_steps`] を送って 0 (前は隠れていた) を返す列を始める。最後のエラーは変えない @test(sake::guests childdlg::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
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
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&User, Hwnd, Hwnd, &str) -> Result<Vec<Step>, End>)]
fn hide_steps(user: &User, hwnd: Hwnd, parent: Hwnd, api: &'static str) -> Result<Vec<Step>, End> {
    if !super::family::shown(user, hwnd) {
        let mut steps = vec![Step::Send(Send::values(hwnd, WM_SHOWWINDOW, 0, 0)), Step::Effect(Effect::HideChild(hwnd))];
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
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(&User, Hwnd) -> bool)]
pub(super) fn focused(user: &User, hwnd: Hwnd) -> bool {
    user.window(hwnd.0).and_then(|window| user.queues.get(&window.thread)).is_some_and(|queue| queue.focus.hwnd() == Some(hwnd))
}

/// SetWindowPos の後ろの窓 `after` と旗 `flags` が、子を並びの端へ動かす測った形なら、その端。
///
/// # 契約
/// - 拒む: 旗が SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE でないか、後ろの窓が HWND_TOP・HWND_BOTTOM でなければ `None`
/// - 後: HWND_TOP は上、HWND_BOTTOM は下 (guest/ownedtool.golden の second.top・second.bottom) @test(sake::guests ownedtool::the_default_host_matches_windows) @kani(user_child_reorder_edge)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> Option<Edge>)]
pub(in crate::win::user32) const fn reorder_edge(after: u32, flags: u32) -> Option<Edge> {
    match (after, flags) {
        (0, REORDER_FLAGS) => Some(Edge::Top),
        (1, REORDER_FLAGS) => Some(Edge::Bottom),
        _ => None,
    }
}

/// 兄弟の並び `siblings` の端 `end` にいる子。
///
/// # 契約
/// - 拒む: 空の並びは `None`
/// - 後: 上は最初、下は最後 @test(sake::guests ownedtool::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (端を見るだけ)
#[flux_rs::spec(fn(&[Hwnd], Edge) -> Option<Hwnd>)]
const fn end_of(siblings: &[Hwnd], end: Edge) -> Option<Hwnd> {
    match (siblings, end) {
        ([first, ..], Edge::Top) => Some(*first),
        ([.., last], Edge::Bottom) => Some(*last),
        ([], Edge::Top | Edge::Bottom) => None,
    }
}

/// 活性化つきで HWND_BOTTOM へ置く SetWindowPos の WM_WINDOWPOSCHANGING の段 (渡した位置と大きさ `given`)。
///
/// # 契約
/// - 後: 後ろの窓が HWND_BOTTOM、旗が SWP_NOSIZE | SWP_NOMOVE の段 @test(sake::guests qlieconf::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, [i32; 4]) -> Step)]
const fn bottom_asked(hwnd: Hwnd, given: [i32; 4]) -> Step {
    Step::Send(Send { hwnd, message: WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd, after: 1, rect: given, flags: 0x0003 }), check: Check::Nothing })
}

/// SetWindowPos で、親 `parent` の子 `hwnd` を兄弟の並びの端へ動かす。`request` は後ろの窓・x・y・cx・cy・旗。
///
/// # 契約
/// - 拒む: コントロール、[`reorder_edge`] の拒む形、見える子なら `End`。親か並びの中の子が無ければ内部の不変条件の違反
/// - 後: 渡した値の WM_WINDOWPOSCHANGING を送り、もう端にいればそれで終え、他は並びを替えて、親のクライアントの左上からの位置の WM_WINDOWPOSCHANGED を送って TRUE を返す列を始める。最後のエラーは変えない @test(sake::guests ownedtool::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
/// - 順序: 並びを替えてから WM_WINDOWPOSCHANGED を送る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd, [u32; 6]) -> Result<Reply, End>)]
fn reorder(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd, request: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let [after, x, y, cx, cy, flags] = request;
    let user = ctx.dll();
    let window = user.window(hwnd.0).ok_or(state("並べ替える子が無い"))?;
    let end = match reorder_edge(after, flags) {
        Some(end) if window.role == Role::Guest => end,
        Some(_) | None => return Err(unsupported(API, User32Case::ChildWindowPos)),
    };
    if super::family::shown(user, hwnd) {
        return Err(unsupported(API, User32Case::ChildInShownParent));
    }
    let siblings = &user.window(parent.0).ok_or(state("子の親が無い"))?.children;
    let stays = end_of(siblings, end) == Some(hwnd);
    let Spot { place, .. } = spot(user, hwnd)?;
    let pos = |message, rect, flags| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd, after, rect, flags }), check: Check::Nothing });
    let mut steps = vec![pos(WM_WINDOWPOSCHANGING, [x, y, cx, cy].map(u32::cast_signed), flags)];
    if !stays {
        steps.push(Step::Effect(Effect::Reorder { hwnd, end }));
        steps.push(pos(WM_WINDOWPOSCHANGED, place, REORDERED_FLAGS));
    }
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 子 `hwnd` を兄弟の並びの端 `end` へ動かす。
///
/// # 契約
/// - 拒む: 子でないか、親が無ければ内部の不変条件の違反
/// - 後: 他の兄弟の順はそのままで、`hwnd` だけが端に移る @test(sake::guests ownedtool::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd, Edge) -> Result<(), End>)]
pub(super) fn place(user: &mut User, hwnd: Hwnd, end: Edge) -> Result<(), End> {
    let Some(Family::Child { parent, .. }) = user.window(hwnd.0).map(|window| window.family) else {
        return Err(state("並べ替える子が無い"));
    };
    let siblings = &mut user.windows.get_mut(&parent).ok_or(state("子の親が無い"))?.children;
    siblings.retain(|sibling| *sibling != hwnd);
    match end {
        Edge::Top => siblings.insert(0, hwnd),
        Edge::Bottom => siblings.push(hwnd),
    }
    Ok(())
}

pub(super) mod shift;

#[cfg(kani)]
mod proofs;
