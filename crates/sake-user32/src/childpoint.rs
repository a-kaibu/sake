//! 点の下の子のウィンドウ (user32 の `ChildWindowFromPoint`・`ChildWindowFromPointEx`・`RealChildWindowFromPoint`)。
//!
//! Windows 実機 (guest/winpoint.golden・guest/realpoint.golden) で測った規則:
//! - 点は親のクライアントの座標。親のクライアントの外なら 0、中なら点を含む最初の子 (Z 順の上から、子の子は見ない)、無ければ親。
//!   右と下の辺は含まない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0、他は最後のエラーを変えない。
//! - ChildWindowFromPointEx の旗は、CWP_SKIPINVISIBLE が WS_VISIBLE の無い子、CWP_SKIPDISABLED が WS_DISABLED の子、
//!   CWP_SKIPTRANSPARENT が WS_EX_TRANSPARENT の子を飛ばす。他のビットは見ない。ChildWindowFromPoint は旗が 0 と同じ。
//! - RealChildWindowFromPoint は WS_VISIBLE の無い子を飛ばし、枠のボタン (BS_GROUPBOX) を、点を含む他の子が無いときだけ答えにする
//!   (guest/dlgpoint.golden)。枠のボタンが重なれば Z 順の下のもの。
//! - どの関数も子の手続きへ何も送らない (WM_NCHITTEST に HTTRANSPARENT を返す子も答えになる)。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::win::api::{Api, unsupported};
use sake::win::args::{Coord, Flags};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::Reply;

use super::family::WS_DISABLED;
use super::control::Kind;
use super::{desktop, Hwnd, Point, Role};

/// 点の下の子の関数。
pub static APIS: [Api; 3] = [
    row!(User32, "ChildWindowFromPoint", child_window_from_point),
    row!(User32, "ChildWindowFromPointEx", child_window_from_point_ex),
    row!(User32, "RealChildWindowFromPoint", real_child_window_from_point),
];

/// CWP_SKIPINVISIBLE。
const SKIP_INVISIBLE: u32 = 1;
/// CWP_SKIPDISABLED。
const SKIP_DISABLED: u32 = 2;
/// CWP_SKIPTRANSPARENT。
const SKIP_TRANSPARENT: u32 = 4;
/// WS_EX_TRANSPARENT。
pub(super) const WS_EX_TRANSPARENT: u32 = 0x20;

/// 旗 `flags` が、WS_VISIBLE の有無が `visible` で様式 `style`・拡張の様式 `ex_style` の子を飛ばすか。
///
/// # 契約
/// - 後: CWP_SKIPINVISIBLE と WS_VISIBLE の無い子、CWP_SKIPDISABLED と WS_DISABLED の子、CWP_SKIPTRANSPARENT と WS_EX_TRANSPARENT の子なら真 @kani(user_child_point_skips)
///
/// 篩型で絞らない: 旗と様式はどの値でも (ビットを比べるだけ)
const fn skipped(flags: u32, visible: bool, style: u32, ex_style: u32) -> bool {
    (flags & SKIP_INVISIBLE != 0 && !visible)
        || (flags & SKIP_DISABLED != 0 && style & WS_DISABLED != 0)
        || (flags & SKIP_TRANSPARENT != 0 && ex_style & WS_EX_TRANSPARENT != 0)
}

/// 親 `parent` のクライアントの点 `at` の下の子 (旗 `flags` の飛ばす子の他) か親。
///
/// # 契約
/// - 拒む: 親が無いか、点が親のクライアントの外なら `None`
/// - 後: 点を含む、飛ばさない最初の子。`boxes` が [`Boxes::Last`] なら、枠のボタンは他の子が無いときだけ。どれも無ければ親 @test(sake::guests winpoint::the_default_host_matches_windows) @test(sake::guests dlgpoint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 点と旗はどの値でも (比べるだけ)
fn under(user: &User, parent: Hwnd, at: Point, (flags, boxes): (u32, Boxes)) -> Option<Hwnd> {
    let window = user.windows.get(&parent)?;
    let (x, y) = (window.client().left.wrapping_add(at.x), window.client().top.wrapping_add(at.y));
    if !window.client().contains(Point { x, y }) {
        return None;
    }
    let mut hits = window.children.iter().copied().filter(|child| {
        user.windows.get(child).is_some_and(|child| child.window.contains(Point { x, y }) && !skipped(flags, child.visible(), child.style, child.ex_style))
    });
    let mut hit = hits.next();
    while boxes == Boxes::Last && hit.is_some_and(|child| group_box(user, child)) {
        let Some(next) = hits.next() else { break };
        hit = Some(next);
    }
    Some(hit.absent(Absent::NotFound, parent))
}

/// 枠のボタン (BS_GROUPBOX) の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Boxes {
    /// 他の子と同じ。
    Counted,
    /// 点を含む他の子が無いときだけ、一番下のものを答えにする (RealChildWindowFromPoint)。
    Last,
}

/// `hwnd` が枠のボタンか。
///
/// # 契約
/// - 後: システムの Button の BS_GROUPBOX なら真 (同じ様式のゲストのクラスは偽) @test(sake::guests dlgpoint::the_default_host_matches_windows) @test(sake::guests winpoint::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
fn group_box(user: &User, hwnd: Hwnd) -> bool {
    user.windows.get(&hwnd).is_some_and(|window| matches!(&window.role, Role::Control(control) if control.kind == Kind::GroupBox))
}

/// 点の下の子の関数の答え。
///
/// # 契約
/// - 拒む: デスクトップの画面の中の点 (他のアプリのウィンドウで決まる) なら `api` の `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: [`under`] の子か親、点が親の外なら 0 (デスクトップの外も)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests winpoint::the_default_host_matches_windows) @test(sake::guests deskinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (u32, (u32, u32)), (u32, Boxes)) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (parent, (x, y)): (u32, (u32, u32)), how: (u32, Boxes)) -> Result<Reply, End> {
    let at = Point { x: x.cast_signed(), y: y.cast_signed() };
    if parent == desktop::DESKTOP {
        if desktop::desktop_rect(ctx.dll().desktop.screen()).contains(at) {
            return Err(unsupported(api, User32Case::PointOnDesktop));
        }
        return Ok(Reply::Return(0));
    }
    if let Err(reply) = super::api::window_or_fail(ctx, parent, 0)? {
        return Ok(reply);
    }
    Ok(Reply::Return(under(ctx.dll(), Hwnd(parent), at, how).map(|hwnd| hwnd.0).absent(Absent::NotFound, 0)))
}

/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: どの子も飛ばさない [`answer`] @test(sake::guests winpoint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Coord, Coord)) -> Result<Reply, End>)]
fn child_window_from_point(ctx: &mut Ctx<'_, '_, User>, (parent, x, y): (Hwnd, Coord, Coord)) -> Result<Reply, End> {
    answer(ctx, "ChildWindowFromPoint", (parent.0, (x.0.cast_unsigned(), y.0.cast_unsigned())), (0, Boxes::Counted))
}

/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: 渡した旗の子を飛ばす [`answer`] @test(sake::guests winpoint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Coord, Coord, Flags)) -> Result<Reply, End>)]
fn child_window_from_point_ex(ctx: &mut Ctx<'_, '_, User>, (parent, x, y, flags): (Hwnd, Coord, Coord, Flags)) -> Result<Reply, End> {
    answer(ctx, "ChildWindowFromPointEx", (parent.0, (x.0.cast_unsigned(), y.0.cast_unsigned())), (flags.0, Boxes::Counted))
}

/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: WS_VISIBLE の無い子を飛ばし、枠のボタンを後回しにする [`answer`] @test(sake::guests winpoint::the_default_host_matches_windows) @test(sake::guests realpoint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Coord, Coord)) -> Result<Reply, End>)]
fn real_child_window_from_point(ctx: &mut Ctx<'_, '_, User>, (parent, x, y): (Hwnd, Coord, Coord)) -> Result<Reply, End> {
    answer(ctx, "RealChildWindowFromPoint", (parent.0, (x.0.cast_unsigned(), y.0.cast_unsigned())), (SKIP_INVISIBLE, Boxes::Last))
}
