//! IWICFormatConverter::Initialize と WICConvertBitmapSource。
//! ゲストの作った源に聞くこと、源の色を読んで変換を用意すること、物を作って消すことは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicconvert.golden・guest/wicedge.golden・guest/wicflat.golden・guest/wicflaterr.golden) で測った。

use sake_core::end::Broken;
use sake_image::clear_below;
use sake_winapi::portable::WordOut;
use sake_winapi::args::{ComObject, EnumNumber, Offset, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Converter;
use crate::guestly::pointed;
use crate::answering::{Stop, foreign, given, settled, stepped};
use crate::object::Object;
pub use crate::object::calls::State;
use crate::refusal::Refusal;
use crate::source::{guest_source, own_facts};
use crate::words::Halves;

mod asks;
#[cfg(test)]
mod tests;

pub use asks::{Asked, Next, Start, Supplied, Wanted};

/// WICConvertBitmapSource の引数: ディザもしきい値も無く、索引の形式へは絵の色から選んだパレットを使う。
pub const CHOSEN: Asked = Asked { dither: 0, palette: 0, threshold: 0.0, kind: 1 };

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

/// `this` の変換器。
pub(super) fn converter<'a>(state: &'a mut State<'_>, this: u32) -> Result<&'a mut Converter, Halt> {
    match state.objects.kind_mut(this) {
        Some(Object::Converter(converter)) => Ok(converter),
        _ => Err(foreign()),
    }
}

/// 変換器 `this` を `next` にして、`next` の持つ参照を足す。
fn became(state: &mut State<'_>, this: u32, next: Converter) -> Result<(), Halt> {
    for held in next.holds() {
        state.objects.add_ref(held, foreign())?;
    }
    *converter(state, this)? = next;
    Ok(())
}

/// 引数を確かめて、変換の用意を頼む。`then` は用意の後で続けるもの。
fn begun(state: &mut State<'_>, start: Start) -> Result<Step<Wanted, Next>, Stop> {
    let Start { this, under, asked, .. } = start;
    converter(state, this)?.open()?;
    given(under)?;
    let clear = clear_below(asked.threshold).ok_or(Refusal::InvalidArgument)?;
    match own_facts(state.objects, under) {
        Ok(_) => Ok(Step::Ask(Wanted::Prepare { under, format: start.format, asked, clear }, Next::Prepared(start))),
        // 初期化していない源は、その参照を一つ持つが、もう一度初期化できる。
        Err(Stop::Refused(refusal)) => {
            state.objects.add_ref(under, foreign())?;
            *converter(state, this)? = Converter::Refused(under);
            Err(refusal.into())
        }
        Err(halted @ Stop::Halted(_)) => Err(halted),
    }
}

/// 用意の済んだ後の答え (HRESULT)。
fn finished(state: &mut State<'_>, start: Start, supplied: Result<Box<super::Ready>, u32>) -> Result<u32, Halt> {
    match supplied {
        Ok(ready) => {
            became(state, start.this, Converter::Ready(*ready))?;
            Ok(0)
        }
        Err(refused) => {
            became(state, start.this, Converter::Broken(start.under))?;
            Ok(refused)
        }
    }
}

/// 初期化の答え `value` の後: WICConvertBitmapSource は、失敗なら作った変換器を消し、成功なら出力先に書く。
fn concluded(state: &mut State<'_>, start: Start, value: u32) -> Stepped {
    let Some(out) = start.out else { return Ok(Step::Done(Answer::new(value))) };
    if value != 0 {
        return Ok(Step::Ask(Wanted::Drop(start.this), Next::Dropped(value)));
    }
    pointed(&mut state.guest, out, start.this)?;
    Ok(Step::Done(Answer::new(0)))
}

/// 引数を確かめた後の、失敗の答えも含む一歩。
fn initialized(state: &mut State<'_>, start: Start) -> Stepped {
    match begun(state, start) {
        Ok(step) => Ok(step),
        Err(stop) => {
            let answer = settled(Err(stop))?;
            concluded(state, start, answer.value)
        }
    }
}

/// 頼みが済んだ後。
fn resumed(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
    match (next, supplied) {
        (Next::Forwarded, Supplied::Done) => Err(Halt::Broken(Broken::State("殻が答える呼び出しが戻った"))),
        (Next::Greeted { under, format, out }, Supplied::Done) => stepped((|| {
            given(under)?;
            Ok(Step::Ask(Wanted::Object(Box::new(Object::Converter(Converter::New))), Next::Made { under, format, out }))
        })()),
        (Next::Made { under, format, out }, Supplied::Made(this)) => initialized(&mut state, Start { this, under, format, asked: CHOSEN, out: Some(out) }),
        (Next::Prepared(start), Supplied::Prepared(prepared)) => {
            let value = finished(&mut state, start, prepared)?;
            concluded(&mut state, start, value)
        }
        (Next::Dropped(value), Supplied::Done) => Ok(Step::Done(Answer::new(value))),
        _ => Err(Halt::Broken(Broken::State("変換器の初期化の頼みと違う答えが届いた"))),
    }
}

/// IWICFormatConverter::Initialize。
pub struct Initialize;

impl Operation for Initialize {
    type Args = (ComObject, ComObject, Va, EnumNumber, EnumNumber, Offset, Offset, ValueType);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 変換器でない物、WIC の物でない源とパレットは止まる
    /// - 後: ゲストの作った源は聞きながら初期化することを頼む。他は、初期化した後は WINCODEC_ERR_WRONGSTATE、源の NULL と 0〜100 でないしきい値は E_INVALIDARG で、変換器は前のまま。初期化していない源はその源の答えで、その源の参照を一つ持つが、もう一度初期化できる (前に断った源の参照は減らさない)。その後の拒み (知らない形式・範囲の外のディザかパレットの種類・要るパレットが無い) は変換器を使えなくする。他は源の参照を持って S_OK @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows) @test(sake_windowscodecs_core::converting::initializing::tests::a_refused_preparation_breaks_the_converter)
    fn start(mut state: State<'_>, (this, under, format, dither, palette, low, high, kind): Self::Args) -> Stepped {
        let threshold = Halves { low: low.0, high: high.0 }.double();
        let asked = Asked { dither: dither.0, palette: palette.0, threshold, kind: kind.0 };
        if guest_source(state.objects, under.0) {
            return Ok(Step::Ask(Wanted::Guest { this: this.0, under: under.0, format, asked }, Next::Forwarded));
        }
        initialized(&mut state, Start { this: this.0, under: under.0, format, asked, out: None })
    }

    fn resume(state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        resumed(state, next, supplied)
    }
}

/// WICConvertBitmapSource。
pub struct ConvertBitmapSource;

impl Operation for ConvertBitmapSource {
    type Args = (Va, ComObject, WordOut);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: WIC の物でない源と、扱わない変換は止まる。形式を読めないか書けなければ access violation
    /// - 後: WICCreateImagingFactory_Proxy が工場を作った後なら、いつも最後のエラーを 0 にする。源の NULL は E_INVALIDARG。他は、同じ形式でも新しい変換器を参照 1 で作り、ディザ無しで初期化した答え。索引の形式へは絵の色から選んだパレットを使う。断れば出力先は触らない @test(sake::guests wicflat::the_default_host_matches_windows) @test(sake::guests wicflaterr::the_default_host_matches_windows) @test(sake_windowscodecs_core::converting::initializing::tests::a_failed_conversion_drops_its_converter)
    fn start(_: State<'_>, (format, under, out): Self::Args) -> Stepped {
        Ok(Step::Ask(Wanted::Greet, Next::Greeted { under: under.0, format, out }))
    }

    fn resume(state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        resumed(state, next, supplied)
    }
}
