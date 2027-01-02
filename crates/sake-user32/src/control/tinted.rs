//! 親が WM_CTLCOLOR* に返すブラシと DC の色で描く、コンボボックスと中の Edit (Windows 実機 guest/comboshow.golden)。
//!
//! 中の Edit は背景の問いと文字の問いに同じ DC を使うので、親が背景の問いで替えた色が文字の問いに残る。使えない Edit は、文字の問いの前に
//! 文字の色を灰色にする。文字の行は DC の背景の色で塗り、その上に文字を書く。

use sake_gdi32::Hgdi;
use sake_geom::{Point, Size};
use sake_user32_core::control::combofit::Band;
use sake_user32_core::control::paint::Part;
use sake_gdi32::colorref::ColorRef;
use sake_gdi32::surface::Rgb;

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;

use super::super::family;
use super::super::needs;
use super::super::syscolor::{Color, rgb};
use super::look;
use super::paint::API;
use super::Kind;
use crate::cases::User32Case;
use crate::{Hwnd, Role, User};

/// 親の返すブラシと色で描く種類か。
///
/// # 契約
/// - 後: コンボボックスと中の Edit は真 @test(sake::guests comboshow::the_default_host_matches_windows)
pub(super) const fn custom(kind: &Kind) -> bool {
    matches!(kind, Kind::ComboBox { .. } | Kind::Edit { in_combo: true, .. })
}

/// 部分 `part` を描いた DC を次の問いまで持っておくか。
///
/// # 契約
/// - 後: 中の Edit の背景は真 @test(sake::guests comboshow::the_default_host_matches_windows)
pub(super) const fn keeps(kind: &Kind, part: Part) -> bool {
    matches!((kind, part), (Kind::Edit { in_combo: true, .. }, Part::Back))
}

/// Edit `hwnd` の DC `dc` を文字の問いまで持つ。前のものは消す。
pub(super) fn keep(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi) {
    if let Some(old) = ctx.dll_mut().control_mut(hwnd).and_then(|control| control.lent_dc.replace(dc.0)) {
        needs::discard_dc(ctx, Hgdi(old));
    }
}

/// Edit `hwnd` が `dc` を持っているか。
pub(crate) fn holds(user: &User, hwnd: Hwnd, dc: Hgdi) -> bool {
    matches!(user.roles.of(hwnd), Role::Control(control) if control.lent_dc == Some(dc.0))
}

/// 文字の問いなら、背景を描いた DC を返す。使えない Edit は文字の色を灰色にする。
///
/// # 契約
/// - 拒む: 持っている DC の色が読めなければ内部の不変条件の違反
/// - 後: 持っていた DC か `None` @test(sake::guests comboshow::the_default_host_matches_windows)
pub(super) fn retaken(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, part: Part) -> Result<Option<Hgdi>, End> {
    if part != Part::Text {
        return Ok(None);
    }
    let Some(dc) = ctx.dll_mut().control_mut(hwnd).and_then(|control| control.lent_dc.take()).map(Hgdi) else {
        return Ok(None);
    };
    if ctx.dll().window(hwnd.0).is_some_and(|window| window.style & family::WS_DISABLED != 0) {
        let (_, background) = needs::dc_colors(ctx, dc).ok_or(state("持っていた DC の色が無い"))?;
        ctx.under_mut().set_control_colors(dc, ColorRef::of(rgb(Color::GrayText)), background);
    }
    Ok(Some(dc))
}

/// 親が DC に残した色。
#[derive(Clone, Copy, Debug)]
pub(super) struct Inks {
    /// 文字の色。
    pub text: Rgb,
    /// 背景を塗るならその色。
    back: Option<Rgb>,
}

/// DC `dc` の色。
///
/// # 契約
/// - 拒む: 番号の色と TA_* の印のある DC は `ControlColorChanged`
/// - 後: 文字の色と背景の色 @test(sake::guests comboshow::the_default_host_matches_windows)
pub(super) fn colors(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> Result<Inks, End> {
    let (text, back) = needs::text_colors(ctx, dc).ok_or_else(|| unsupported(API, User32Case::ControlColorChanged))?;
    Ok(Inks { text, back })
}

/// 背景の色が既定と違えば、Edit の文字の行を背景の色で塗る。
///
/// # 契約
/// - 拒む: 塗れなければ `End`
/// - 後: 文字の行が背景の色 @test(sake::guests comboshow::the_default_host_matches_windows)
pub(super) fn band(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, (size, origin): (Size<u32>, Point<i64>), inks: Inks) -> Result<(), End> {
    let Some(back) = inks.back.filter(|back| *back != rgb(Color::Window)) else {
        return Ok(());
    };
    let line = needs::text_size(ctx, dc, b"0")?;
    needs::draw_look(ctx, dc, &look::band_ops(Band { size, top: origin.y, height: line.height, color: back }))
}
