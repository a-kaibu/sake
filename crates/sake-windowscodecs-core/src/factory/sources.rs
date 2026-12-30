//! 工場が源から作る方法 (CreateBitmapFromSource・CreateBitmapFromSourceRect・CreateDecoderFromStream・CreateDecoderFromFilename)。
//! ゲストの作った源に聞くこと、画素を写すこと、ファイルと流れを読むことは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicwrap.golden・guest/wicedge.golden・guest/wicbitmap.golden・guest/wicdecoder.golden・
//! guest/wicheld.golden) で測った。

use sake_core::end::Broken;
use sake_image::{Rect, Size};
use sake_winapi::args::{AccessMask, ComObject, EnumNumber, Pixel, Span};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::answering::{Stop, foreign, given, settled};
use crate::bitmap::{Bitmap, Pixels};
use crate::cases::WindowscodecsCase;
use crate::lock::Locks;
use crate::object::Object;
pub use crate::object::calls::State;
use crate::rect::{Wish, cut};
use crate::refusal::Refusal;
use crate::source::{self, Facts, reads_guest};

mod asks;
#[cfg(test)]
mod tests;

pub use asks::{Next, Part, Supplied, Wanted};

/// WICDecodeMetadataCacheOnLoad。
const ON_LOAD: u32 = 1;

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

/// 止まるなら答え、そうでなければ続き。
fn answered(result: Result<Step<Wanted, Next>, Stop>) -> Stepped {
    match result {
        Ok(step) => Ok(step),
        Err(stop) => settled(Err(stop)).map(Step::Done),
    }
}

/// `this` が工場であること。
fn factory(state: &State<'_>, this: u32) -> Result<(), Stop> {
    if matches!(state.objects.kind_ref(this), Some(Object::Factory)) { Ok(()) } else { Err(foreign().into()) }
}

/// 源 `under` を、仮想関数の表を通して呼ぶか: ゲストの作った物か、その上に作った WIC の物。
fn guest_source(state: &State<'_>, under: u32) -> bool {
    under != 0 && (state.objects.kind_ref(under).is_none() || reads_guest(state.objects, under))
}

/// WIC の物の源 `under` の大きさ・形式・解像度。ゲストの作った源を毎回読むビットマップは断る。
fn facts(state: &State<'_>, under: u32) -> Result<Facts, Stop> {
    let viewed = matches!(state.objects.kind_ref(under), Some(Object::Bitmap(bitmap)) if bitmap.guest().is_some());
    if state.objects.kind_ref(under).is_none() || viewed {
        return Err(Halt::Refused(WindowscodecsCase::ForeignSource.into()).into());
    }
    Ok(source::facts(state.objects, under)?)
}

/// 新しい物を作って `out` に書く頼み。
fn made(bitmap: Bitmap, out: Va) -> Step<Wanted, Next> {
    Step::Ask(Wanted::Object(Box::new(Object::Bitmap(bitmap))), Next::Made(out))
}

/// 源を持つビットマップ。
const fn holding(facts: Facts, palette: Option<sake_image::Palette>, pixels: Pixels) -> Bitmap {
    Bitmap { size: facts.size, format: facts.format, resolution: facts.resolution, palette, locks: Locks::Free, pixels }
}

/// [`CreateBitmapFromSource`] の呼び出し。
fn whole(state: &mut State<'_>, this: u32, under: u32, option: u32, out: Va) -> Result<Step<Wanted, Next>, Stop> {
    // ゲストの作った源は、源に聞きながら作る。ゲストの作った源を読むビットマップは、0 の作り方ではそのまま返す。
    let itself = option == 0 && matches!(state.objects.kind_ref(under), Some(Object::Bitmap(_)));
    if !itself && guest_source(state, under) {
        factory(state, this)?;
        given(out.get())?;
        return Ok(Step::Ask(Wanted::Guest { under, out: out.get(), part: Part::Whole(option) }, Next::Forwarded));
    }
    factory(state, this)?;
    given(out.get())?;
    given(under)?;
    if option > 2 {
        return Err(Refusal::InvalidArgument.into());
    }
    if itself {
        state.objects.add_ref(under, foreign())?;
        state.guest.write(out, &under.to_le_bytes())?;
        return Ok(Step::Done(Answer::new(0)));
    }
    let facts = facts(state, under)?;
    let Size { width, height } = facts.size;
    Ok(match option {
        0 => Step::Ask(Wanted::Carried { under }, Next::Viewed { under, out }),
        1 => {
            state.objects.add_ref(under, foreign())?;
            made(holding(facts, None, Pixels::Pending(under)), out)
        }
        _ => Step::Ask(Wanted::Copy { under, rect: Rect { x: 0, y: 0, size: Size { width, height } } }, Next::Copied(out)),
    })
}

/// 矩形の引数。
struct Asked {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// [`CreateBitmapFromSourceRect`] の呼び出し。
fn part(state: &State<'_>, this: u32, under: u32, asked: Asked, out: Va) -> Result<Step<Wanted, Next>, Stop> {
    factory(state, this)?;
    given(out.get())?;
    let Asked { x, y, width, height } = asked;
    if guest_source(state, under) {
        return Ok(Step::Ask(Wanted::Guest { under, out: out.get(), part: Part::Cut { x, y, width, height } }, Next::Forwarded));
    }
    given(under)?;
    let whole = facts(state, under)?.size;
    let (x, width) = cut(Wish { start: x, count: width }, whole.width)?;
    let (y, height) = cut(Wish { start: y, count: height }, whole.height)?;
    Ok(Step::Ask(Wanted::Copy { under, rect: Rect { x, y, size: Size { width, height } } }, Next::Copied(out)))
}

/// 源から作る方法の、頼みが済んだ後。
fn resumed(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
    match (next, supplied) {
        (Next::Copied(out), Supplied::Copied(bitmap)) => Ok(made(*bitmap, out)),
        (Next::Viewed { under, out }, Supplied::Carried(palette)) => answered((|| {
            let facts = facts(&state, under)?;
            state.objects.add_ref(under, foreign())?;
            Ok(made(holding(facts, palette, Pixels::View(under)), out))
        })()),
        (Next::Made(out), Supplied::Made(address)) => {
            state.guest.write(out, &address.to_le_bytes())?;
            Ok(Step::Done(Answer::new(0)))
        }
        _ => Err(Halt::Broken(Broken::State("源から作る方法の頼みと違う答えが届いた"))),
    }
}

/// IWICImagingFactory::CreateBitmapFromSource。
pub struct CreateBitmapFromSource;

impl Operation for CreateBitmapFromSource {
    type Args = (ComObject, ComObject, EnumNumber, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 工場でない物と、WIC の物でない源は止まる。出力先に書けなければ access violation
    /// - 後: ゲストの作った源は聞きながら作ることを頼む。他は源か出力先の NULL と 3 以上の `option` が E_INVALIDARG。0 はビットマップの源ならその物に参照を足して返し、他の源なら毎回源を読むビットマップ、1 は初めて使うときに全て写すビットマップ、2 は今写したビットマップを作る @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake_windowscodecs_core::factory::sources::tests::a_source_becomes_a_bitmap_by_the_option)
    fn start(mut state: State<'_>, (this, under, option, out): Self::Args) -> Stepped {
        answered(whole(&mut state, this.0, under.0, option.0, out))
    }

    fn resume(state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        resumed(state, next, supplied)
    }
}

/// IWICImagingFactory::CreateBitmapFromSourceRect。
pub struct CreateBitmapFromSourceRect;

impl Operation for CreateBitmapFromSourceRect {
    type Args = (ComObject, ComObject, Pixel, Pixel, Span, Span, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 工場でない物と、WIC の物でない源は止まる。出力先に書けなければ access violation
    /// - 後: ゲストの作った源は聞きながら作ることを頼む。他は源か出力先の NULL が E_INVALIDARG、範囲の拒みは [`cut`] で、残りは源に切り詰めた矩形を今写したビットマップを作る @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake_windowscodecs_core::factory::sources::tests::a_rectangle_is_cut_to_the_source) @kani(wic_ranges_are_cut)
    fn start(state: State<'_>, (this, under, x, y, width, height, out): Self::Args) -> Stepped {
        let asked = Asked { x: x.0, y: y.0, width: width.0, height: height.0 };
        answered(part(&state, this.0, under.0, asked, out))
    }

    fn resume(state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        resumed(state, next, supplied)
    }
}

/// IWICImagingFactory::CreateDecoderFromStream。
pub struct CreateDecoderFromStream;

impl Operation for CreateDecoderFromStream {
    type Args = (ComObject, ComObject, Va, EnumNumber, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 工場でない物は止まる
    /// - 後: 流れか出力先の NULL は E_INVALIDARG。他は流れを読んでデコーダーを作ることを頼む。作り手の好みはどの値でも同じ @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicheld::the_default_host_matches_windows) @test(sake_windowscodecs_core::factory::sources::tests::a_decoder_is_asked_for_after_the_checks) @kani(wic_faults_are_failures)
    fn start(state: State<'_>, (this, stream, _, cache, out): Self::Args) -> Stepped {
        answered((|| {
            factory(&state, this.0)?;
            given(out.get())?;
            given(stream.0)?;
            Ok(Step::Ask(Wanted::Stream { stream: stream.0, out: out.get(), on_load: cache.0 == ON_LOAD }, Next::Forwarded))
        })())
    }

    fn resume(state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        resumed(state, next, supplied)
    }
}

/// IWICImagingFactory::CreateDecoderFromFilename。
pub struct CreateDecoderFromFilename;

impl Operation for CreateDecoderFromFilename {
    type Args = (ComObject, Va, Va, AccessMask, EnumNumber, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 工場でない物は止まる
    /// - 後: 名前か出力先の NULL は E_INVALIDARG。他はファイルを開いてデコーダーを作ることを頼む @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake_windowscodecs_core::factory::sources::tests::a_decoder_is_asked_for_after_the_checks) @kani(wic_faults_are_failures)
    fn start(state: State<'_>, (this, name, _, access, cache, out): Self::Args) -> Stepped {
        answered((|| {
            factory(&state, this.0)?;
            given(name.get())?;
            given(out.get())?;
            Ok(Step::Ask(Wanted::Open { name: name.get(), access: access.0, out: out.get(), on_load: cache.0 == ON_LOAD }, Next::Forwarded))
        })())
    }

    fn resume(state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        resumed(state, next, supplied)
    }
}
