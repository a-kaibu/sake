//! msctls_progress32 のコントロール: テンプレートから作る形と、描き方。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake_geom::Size;
use sake_user32_core::control::plan::progress_class;
use sake_user32_core::progress::Bar;
use sake_user32_core::template::ItemClass;

use super::look::{self, Reach};
use super::{Kind, Surroundings};
use crate::{Hwnd, User};
use crate::cases::User32Case;

/// 項目 `class` のまわりの事情。版 6 の manifest のプロセスが進み具合の棒を作るなら、comctl32 が読み込まれる。
///
/// # 契約
/// - 拒む: 進み具合の棒で manifest が測っていない形なら `End`
/// - 後: comctl32 の読み込みと版 6 か。版 6 の棒なら comctl32 を読み込んだ動作を覚える @test(sake::guests progcc6::the_default_host_matches_windows) @test(sake::guests dialog::the_default_host_matches_windows)
pub(crate) fn surroundings(ctx: &mut Ctx<'_, '_, User>, class: &ItemClass, blank: bool) -> Result<Surroundings, End> {
    let version6 = progress_class(class) && crate::derived::class::common_controls_6(ctx, "DialogBoxParamA")?;
    if version6 {
        ctx.parts().1.deeds.mark(Deed::ManifestClass);
    }
    Ok(Surroundings { blank, comctl32: crate::needs::comctl32_loaded(ctx), version6 })
}

/// 版 6 でない棒は、滑らか (PBS_SMOOTH) なものの描き方だけを測った。
///
/// # 契約
/// - 拒む: 滑らかでない版 6 でない棒なら `UnmeasuredControlFace`
/// - 後: 他は何もしない @test(sake::guests dialog::the_default_host_matches_windows)
pub(super) fn refuse_rough(kind: &Kind, smooth: bool) -> Result<(), End> {
    if matches!(kind, Kind::Progress { .. }) && !smooth {
        return Err(unsupported(super::paint::API, User32Case::UnmeasuredControlFace));
    }
    Ok(())
}

/// 版 6 の棒 `hwnd` (状態は `bar`) を描いて画面へ見せる。親に縁を描かず、枠ごと自分の DC に描く。
///
/// # 契約
/// - 拒む: DC を作れないか、[`crate::derived::progress::draw`] の拒むものなら `End`
/// - 後: 棒を自分の DC に描いた @test(sake::guests progcc6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn themed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, bar: Bar) -> Result<(), End> {
    let dc = super::paint::control_dc(ctx, hwnd, false)?;
    crate::derived::progress::draw(ctx, hwnd, bar, dc)?;
    crate::needs::discard_dc(ctx, dc);
    crate::needs::present(ctx, hwnd);
    Ok(())
}

/// 版 6 でない滑らかな棒の中の絵 (大きさ `size` のコントロール)。
///
/// # 契約
/// - 後: 縁の内の幅に [`look::progress_length`] の長さの棒 @test(sake::guests dialog::the_default_host_matches_windows)
#[must_use]
pub(super) fn classic(size: Size<u32>, reach: Reach) -> Vec<sake_gdi32::look::Op> {
    look::progress_ops(size, look::progress_length(size.width.saturating_sub(2), reach))
}
