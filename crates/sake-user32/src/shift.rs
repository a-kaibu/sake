//! ウィンドウの中身を動かす関数 (ScrollWindow・ScrollWindowEx)。動かす点と描き直しの点の計算は [`sake_user32_core::shift`]。
//!
//! Windows 実機 (guest/scrollwin.golden) で測った規則:
//! - 動かすのはクライアントの画素で、描き直しの要る所の画素は前のまま残る。
//! - ScrollWindow は描き直しの要る所を更新の領域に足し、背景の消去を求める。ScrollWindowEx は SW_INVALIDATE でだけ足し、SW_ERASE でだけ
//!   消去を求める。返す値は描き直しの要る所の領域の種類で、SW_INVALIDATE が無くても領域と囲む長方形を返す。
//! - 見えないウィンドウは何も変えない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE。

use sake_gdi32::windowed::Pane;
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, TRUE, unsupported};
use sake::win::args::{Coord, Flags, Hrgn};
use sake::win::ctx::Ctx;
use sake::win::{Reply, access_violation, state};
use sake_gdi32::Hgdi;
use sake_gdi32::regions::complexity;
use sake_gdi32::surface::{Area, Region};
use sake_user32_core::shift::{Scrolled, scrolled};

use crate::cases::User32Case;
use crate::desktop::desktop_rect;
use crate::paint::{own, update_sides};
use crate::validate::{Change, change};
use crate::{Hwnd, Rect, User, family, imewnd, needs};

/// 関数の表。
pub static APIS: [Api; 2] = [
    row!(User32, "ScrollWindow", scroll_window),
    row!(User32, "ScrollWindowEx", scroll_window_ex),
];

/// SW_SCROLLCHILDREN。
const SW_SCROLLCHILDREN: u32 = 0b001;
/// SW_INVALIDATE。
const SW_INVALIDATE: u32 = 0b010;
/// SW_ERASE。
const SW_ERASE: u32 = 0b100;

/// 見えるウィンドウの中身を動かして、描き直しの要る所を返す。見えないウィンドウでは何もしない。
///
/// # 契約
/// - 拒む: 子か見える子のあるウィンドウ、キャレットを持つウィンドウ、画面の外へ出たウィンドウ、kome の失敗なら `End`
/// - 後: クライアントの画素を動かしてホストへ見せ、前の更新の領域と合わせた答え @test(sake::guests scrollwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を動かした後で止まる
fn move_pixels(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, by: (i64, i64), part: Option<Area>, clip: Option<Area>) -> Result<Scrolled, End> {
    let user = ctx.dll();
    if !family::shown(user, hwnd) {
        return Ok(Scrolled::default());
    }
    let window = user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
    let child_shown = window.children.iter().any(|child| user.window(child.0).is_some_and(crate::Window::visible));
    if window.style & family::WS_CHILD != 0 || child_shown {
        return Err(unsupported(api, User32Case::ScrollWindowFamily));
    }
    if user.carets.values().any(|caret| caret.owner == Some(hwnd)) {
        return Err(unsupported(api, User32Case::ScrollWindowCaret));
    }
    let (screen, client) = (desktop_rect(user.desktop.screen()), window.client());
    if client.left < screen.left || client.top < screen.top || client.right > screen.right || client.bottom > screen.bottom {
        return Err(unsupported(api, User32Case::ScrollWindowOffScreen));
    }
    let (width, height) = client.size();
    let bounds = Area { left: 0, top: 0, right: i64::from(width), bottom: i64::from(height) };
    let done = scrolled(bounds, part, clip, by, &window.update);
    if !done.copy.is_empty() {
        let (_, surfaces, _) = needs::surfaces(ctx);
        let drawn: Option<Result<(), End>> = surfaces.draw(Pane::Client(hwnd), |canvas| {
            copy_within(canvas, width, &done.copy, by);
            Ok(())
        });
        drawn.ok_or(state("ウィンドウの面が無い"))??;
        needs::present(ctx, hwnd);
    }
    Ok(done)
}

/// 幅 `width` の 32 ビットの画素の面 `canvas` で、`copy` の各点へ、そこから `by` を引いた点の画素を写す。面の外の点は写さない。
///
/// # 契約
/// - 後: `copy` の点は写す前の面の画素、他は変わらない @test(sake::guests scrollwin::the_default_host_matches_windows)
/// - 変える: canvas
fn copy_within(canvas: &mut [u8], width: u32, copy: &Region, (dx, dy): (i64, i64)) {
    let before = canvas.to_vec();
    let stride = i64::from(width).saturating_mul(4);
    let offset = |x: i64, y: i64| usize::try_from(y.saturating_mul(stride).saturating_add(x.saturating_mul(4))).ok();
    for area in copy.areas() {
        let Ok(length) = usize::try_from(area.right.saturating_sub(area.left).saturating_mul(4)) else { continue };
        for y in area.top..area.bottom {
            let from = offset(area.left.saturating_sub(dx), y.saturating_sub(dy)).and_then(|start| before.get(start..start.checked_add(length)?));
            let to = offset(area.left, y).and_then(|start| canvas.get_mut(start..start.checked_add(length)?));
            if let (Some(from), Some(to)) = (from, to) {
                to.copy_from_slice(from);
            }
        }
    }
}

/// 呼んだスレッドのウィンドウ `hwnd` と、部分と切り抜きの RECT (NULL は `None`)。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、kome の失敗なら `End`
/// - 後: 内の答えは、二つの長方形か、無いウィンドウの答え (ERROR_INVALID_WINDOW_HANDLE で 0) か、読めない RECT の access violation @test(sake::guests scrollwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn arguments(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, rects: [Va; 2]) -> Result<Result<[Option<Area>; 2], Reply>, End> {
    if ctx.dll().window(hwnd.0).is_none() {
        return Ok(Err(imewnd::missing(ctx, hwnd.0, 0)?));
    }
    own(ctx, api, hwnd.0)?;
    let eip = ctx.at().eip;
    let mut found = [None; 2];
    for (slot, at) in found.iter_mut().zip(rects) {
        if at.get() == 0 {
            continue;
        }
        let mut bytes = [0u8; 16];
        if let Err(fault) = abi::read_into(ctx.core().process, ctx.env(), at, &mut bytes).or_fault()? {
            return Ok(Err(Reply::Raise(access_violation(eip, fault))));
        }
        let rect = Rect::from_bytes(bytes);
        *slot = Some(Area { left: rect.left.into(), top: rect.top.into(), right: rect.right.into(), bottom: rect.bottom.into() });
    }
    Ok(Ok(found))
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、[`move_pixels`] の拒むウィンドウなら `End`
/// - 後: 中身を動かし、描き直しの要る所を消去を求めて更新の領域に足して TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests scrollwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を動かした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Coord, Coord, Va, Va)) -> Result<Reply, End>)]
fn scroll_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, x, y, part, clip): (Hwnd, Coord, Coord, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ScrollWindow";
    let [part, clip] = match arguments(ctx, API, hwnd, [part, clip])? {
        Ok(rects) => rects,
        Err(reply) => return Ok(reply),
    };
    let done = move_pixels(ctx, API, hwnd, (i64::from(x.0), i64::from(y.0)), part, clip)?;
    change(ctx, hwnd, done.changed.areas(), Change::Add { erase: true })?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、[`move_pixels`] の拒むウィンドウ、SW_SCROLLCHILDREN・SW_INVALIDATE・SW_ERASE の他の旗、領域でない hrgnUpdate なら `End`
/// - 後: 中身を動かし、`SW_INVALIDATE` なら描き直しの要る所を更新の領域に足す (`SW_ERASE` で消去を求める)。hrgnUpdate と prcUpdate にその領域と囲む長方形を書いて、領域の種類を返す。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests scrollwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を動かした後で、prcUpdate を書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Coord, Coord, Va, Va, Hrgn, Va, Flags)) -> Result<Reply, End>)]
fn scroll_window_ex(ctx: &mut Ctx<'_, '_, User>, (hwnd, x, y, part, clip, region, out, flags): (Hwnd, Coord, Coord, Va, Va, Hrgn, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "ScrollWindowEx";
    let [part, clip] = match arguments(ctx, API, hwnd, [part, clip])? {
        Ok(rects) => rects,
        Err(reply) => return Ok(reply),
    };
    if flags.0 & !(SW_SCROLLCHILDREN | SW_INVALIDATE | SW_ERASE) != 0 {
        return Err(unsupported(API, User32Case::ScrollWindowFlags));
    }
    if region.0 != 0 && !needs::is_region(ctx, region.0) {
        return Err(unsupported(API, User32Case::ScrollWindowRegion));
    }
    let done = move_pixels(ctx, API, hwnd, (i64::from(x.0), i64::from(y.0)), part, clip)?;
    if flags.0 & SW_INVALIDATE != 0 {
        change(ctx, hwnd, done.changed.areas(), Change::Add { erase: flags.0 & SW_ERASE != 0 })?;
    }
    let kind = complexity(&done.changed);
    if out.get() != 0 {
        let sides = update_sides(done.changed.bounds()).ok_or(state("描き直しの所が 32 ビットに収まらない"))?;
        let mut bytes = Vec::with_capacity(16);
        for side in sides {
            bytes.extend_from_slice(&side.to_le_bytes());
        }
        let eip = ctx.at().eip;
        if let Err(fault) = abi::write_bytes(ctx.core().process, ctx.env(), out, &bytes).or_fault()? {
            return Ok(Reply::Raise(access_violation(eip, fault)));
        }
    }
    if region.0 != 0 {
        needs::set_region(ctx, Hgdi(region.0), done.changed);
    }
    Ok(Reply::Return(kind))
}
