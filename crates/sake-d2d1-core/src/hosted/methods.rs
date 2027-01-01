//! ID2D1HwndRenderTarget の CheckWindowState と Resize、ID2D1DCRenderTarget の BindDC。

use sake_geom::Rect;

use super::*;
use crate::dc::bound;

/// ID2D1HwndRenderTarget::CheckWindowState。
pub struct CheckWindowState;

impl Operation for CheckWindowState {
    type Args = (ComObject,);
    type State<'a> = Hosted<'a>;
    type Ask = Wanted;
    type Next = Resumed;

    /// # 契約
    /// - 拒む: ウィンドウの描画先でない
    /// - 後: ウィンドウが最小化しているかを頼む @test(sake_d2d1_core::hosted::tests::a_window_target_is_resized) @test(sake::guests d2dfail::the_default_host_matches_windows)
    fn start(mut hosted: Hosted<'_>, (this,): Self::Args) -> Stepped {
        let Place::Window { hwnd, .. } = target(&mut hosted, this.0)?.place else { return Err(refused(D2d1Case::NotObject)) };
        Ok(Step::Ask(Wanted::Minimized(hwnd), Resumed::Checked { this: this.0 }))
    }

    /// # 契約
    /// - 後: [`Occlusion::asked`] の答え @test(sake::guests d2dfail::the_default_host_matches_windows)
    fn resume(mut hosted: Hosted<'_>, next: Resumed, minimized: u32) -> Stepped {
        let Resumed::Checked { this } = next else { return Err(refused(D2d1Case::NotObject)) };
        let Place::Window { occlusion, .. } = &mut target(&mut hosted, this)?.place else { return Err(refused(D2d1Case::NotObject)) };
        let (answer, after) = occlusion.asked(minimized != 0);
        *occlusion = after;
        done(answer)
    }
}

/// 描く画素を持ち直す頼み。
const fn renewing(target: u32, pixels: [u32; 2]) -> Stepped {
    Ok(Step::Ask(Wanted::Renew { target, pixels }, Resumed::Renewed))
}

/// ID2D1HwndRenderTarget::Resize。
pub struct Resize;

impl Operation for Resize {
    type Args = (ComObject, Va);
    type State<'a> = Hosted<'a>;
    type Ask = Wanted;
    type Next = Resumed;

    /// # 契約
    /// - 拒む: ウィンドウの描画先でないか、NULL の番地
    /// - 後: 描いている間は D2DERR_WRONG_STATE。大き過ぎれば D2DERR_EXCEEDS_MAX_BITMAP_SIZE で、次に大きさを変えられるまで EndDraw が D2DERR_RECREATE_TARGET を返す。大きさが違えば描く画素を持ち直す @test(sake_d2d1_core::hosted::tests::a_window_target_is_resized) @test(sake::guests d2dtarget::the_default_host_matches_windows)
    fn start(mut hosted: Hosted<'_>, (this, size): Self::Args) -> Stepped {
        given(&[size])?;
        target(&mut hosted, this.0)?;
        let asked = words::<2>(&mut hosted.guest, size)?;
        let held = target(&mut hosted, this.0)?;
        let drawing = held.scene.drawing();
        let Place::Window { lost, .. } = &mut held.place else { return Err(refused(D2d1Case::NotObject)) };
        if drawing {
            return done(WRONG_STATE);
        }
        *lost = asked.iter().any(|side| *side > LARGEST);
        if *lost {
            return done(TOO_LARGE);
        }
        if asked == held.pixels {
            return done(S_OK);
        }
        held.pixels = asked;
        renewing(this.0, asked)
    }

    fn resume(_: Hosted<'_>, _: Resumed, _: u32) -> Stepped {
        done(S_OK)
    }
}

/// ID2D1DCRenderTarget::BindDC。
pub struct BindDc;

impl Operation for BindDc {
    type Args = (ComObject, Hdc, Va);
    type State<'a> = Hosted<'a>;
    type Ask = Wanted;
    type Next = Resumed;

    /// # 契約
    /// - 拒む: DC の描画先でない
    /// - 後: NULL の DC は E_INVALIDARG、描いている間は D2DERR_WRONG_STATE。他は長方形を読んで DC かを頼む @test(sake_d2d1_core::hosted::tests::a_dc_is_bound) @test(sake::guests d2ddc::the_default_host_matches_windows)
    fn start(mut hosted: Hosted<'_>, (this, dc, rect): Self::Args) -> Stepped {
        let held = target(&mut hosted, this.0)?;
        if !matches!(held.place, Place::Dc { .. }) {
            return Err(refused(D2d1Case::NotObject));
        }
        let drawing = held.scene.drawing();
        if dc.0 == 0 {
            return done(E_INVALIDARG);
        }
        let rect = words::<4>(&mut hosted.guest, rect)?;
        if drawing {
            return done(WRONG_STATE);
        }
        Ok(Step::Ask(Wanted::IsDc(dc.0), Resumed::Binding { this: this.0, dc: dc.0, rect }))
    }

    /// # 契約
    /// - 拒む: DC でない番号 (`UnmeasuredTarget`) と、大き過ぎる長方形 (`HugeImage`)
    /// - 後: DC と長方形を覚え、長方形の大きさの新しい画素を持って S_OK @test(sake_d2d1_core::hosted::tests::a_dc_is_bound) @test(sake::guests d2ddc::the_default_host_matches_windows)
    fn resume(mut hosted: Hosted<'_>, next: Resumed, answer: u32) -> Stepped {
        let Resumed::Binding { this, dc, rect } = next else { return done(S_OK) };
        if answer == 0 {
            return Err(refused(D2d1Case::UnmeasuredTarget));
        }
        let [left, top, right, bottom] = rect.map(u32::cast_signed);
        let area = bound(Rect { left, top, right, bottom });
        let pixels = [area.pixels.width, area.pixels.height];
        if pixels.iter().any(|side| *side > LARGEST) {
            return Err(refused(D2d1Case::HugeImage));
        }
        let held = target(&mut hosted, this)?;
        held.pixels = pixels;
        let Place::Dc { dc: bound_dc, origin, .. } = &mut held.place else { return Err(refused(D2d1Case::NotObject)) };
        (*bound_dc, *origin) = (dc, [area.origin.x, area.origin.y]);
        renewing(this, pixels)
    }
}
