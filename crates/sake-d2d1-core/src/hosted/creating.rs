//! CreateHwndRenderTarget と CreateDCRenderTarget。

use super::*;

/// NULL を書いて `code` を答える。
fn failed(hosted: &mut Hosted<'_>, out: u32, code: u32) -> Stepped {
    put(&mut hosted.guest, Va::new(out), &[0])?;
    done(code)
}

/// 描画先を作る頼み。
const fn making(plan: Plan, out: u32) -> Stepped {
    Ok(Step::Ask(Wanted::Make(plan), Resumed::Made { out }))
}

/// 作った描画先 `address` を書いて S_OK。
fn made(hosted: &mut Hosted<'_>, next: Resumed, address: u32) -> Stepped {
    let Resumed::Made { out } = next else { return Err(refused(D2d1Case::NotObject)) };
    put(&mut hosted.guest, Va::new(out), &[address])?;
    done(S_OK)
}

/// 工場でなければ拒む。
fn factory(hosted: &Hosted<'_>, this: ComObject) -> Result<(), Halt> {
    if hosted.objects.is_factory(this.0) { Ok(()) } else { Err(refused(D2d1Case::NotObject)) }
}

/// ID2D1Factory::CreateHwndRenderTarget。
pub struct CreateHwndRenderTarget;

impl Operation for CreateHwndRenderTarget {
    type Args = (ComObject, Va, Va, Va);
    type State<'a> = Hosted<'a>;
    type Ask = Wanted;
    type Next = Resumed;

    /// # 契約
    /// - 拒む: 工場でないか、NULL の番地
    /// - 後: 記述を読んで、ウィンドウがあるかを頼む @test(sake_d2d1_core::hosted::tests::a_window_target_is_checked_in_order) @test(sake::guests d2dtarget::the_default_host_matches_windows)
    fn start(mut hosted: Hosted<'_>, (this, properties, place, out): Self::Args) -> Stepped {
        factory(&hosted, this)?;
        given(&[properties, place, out])?;
        let properties = words::<7>(&mut hosted.guest, properties)?;
        let window = words::<4>(&mut hosted.guest, place)?;
        Ok(Step::Ask(Wanted::Exists(window[0]), Resumed::Windowed { factory: this.0, properties, window, out: out.get() }))
    }

    /// # 契約
    /// - 拒む: 測っていない形式
    /// - 後: ウィンドウが無い誤り、記述の番号か一インチの点の数の誤り (E_INVALIDARG)、形式の誤り、大き過ぎる誤りの順に調べ、どれも NULL を書く。無ければ描画先を作って S_OK @kani(d2d_window_targets) @test(sake_d2d1_core::hosted::tests::a_window_target_is_checked_in_order) @test(sake::guests d2dtarget::the_default_host_matches_windows)
    fn resume(mut hosted: Hosted<'_>, next: Resumed, answer: u32) -> Stepped {
        let Resumed::Windowed { factory, properties: [kind, code, alpha, across, down, usage, level], window: [hwnd, width, height, present], out } = next else {
            return made(&mut hosted, next, answer);
        };
        if answer == 0 {
            return failed(&mut hosted, out, INVALID_WINDOW);
        }
        let known = form::known_window(form::Window { kind, usage, level, present });
        let Some(dots) = form::dots([across, down].map(Real::from_bits), [DPI; 2]).filter(|_| known) else {
            return failed(&mut hosted, out, E_INVALIDARG);
        };
        let format = match form::window_format(form::Requested { code, alpha }).map_err(|case| refused(D2d1Case::from(case)))? {
            Ok(format) => format,
            Err(failure) => return failed(&mut hosted, out, failure),
        };
        let pixels = [width, height];
        if pixels.iter().any(|side| *side > LARGEST) {
            return failed(&mut hosted, out, TOO_LARGE);
        }
        making(Plan { factory, canvas: Canvas::Window { kind, hwnd, pixels }, format, dots }, out)
    }
}

/// ID2D1Factory::CreateDCRenderTarget。
pub struct CreateDcRenderTarget;

impl Operation for CreateDcRenderTarget {
    type Args = (ComObject, Va, Va);
    type State<'a> = Hosted<'a>;
    type Ask = Wanted;
    type Next = Resumed;

    /// # 契約
    /// - 拒む: 工場でないか、NULL の番地か、測っていない形式
    /// - 後: 記述の番号か一インチの点の数の誤りは E_INVALIDARG、形式の誤りはその答えで、どちらも NULL を書く。他は何も結び付けていない描画先を作る @test(sake_d2d1_core::hosted::tests::a_window_target_is_checked_in_order) @test(sake::guests d2ddc::the_default_host_matches_windows)
    fn start(mut hosted: Hosted<'_>, (this, properties, out): Self::Args) -> Stepped {
        factory(&hosted, this)?;
        given(&[properties, out])?;
        let [kind, code, alpha, across, down, usage, level] = words::<7>(&mut hosted.guest, properties)?;
        let known = form::known_window(form::Window { kind, usage, level, present: 0 });
        let Some(dots) = form::dots([across, down].map(Real::from_bits), [DPI; 2]).filter(|_| known) else {
            return failed(&mut hosted, out.get(), E_INVALIDARG);
        };
        let format = match form::dc_format(form::Requested { code, alpha }).map_err(|case| refused(D2d1Case::from(case)))? {
            Ok(format) => format,
            Err(failure) => return failed(&mut hosted, out.get(), failure),
        };
        making(Plan { factory: this.0, canvas: Canvas::Dc { kind }, format, dots }, out.get())
    }

    fn resume(mut hosted: Hosted<'_>, next: Resumed, address: u32) -> Stepped {
        made(&mut hosted, next, address)
    }
}
