//! IWICBitmapFrameEncode の方法。画素はゲストのメモリから読み、流れへ書くのは殻に頼む。
//!
//! 全て Windows 実機 (guest/wicencbmp.golden) で測った。
//! - 行は一度に何行でも、何度に分けても書ける。見出しは最初に書ける呼び出しが流れの今の位置へ書き、行は流れの先頭から数えた
//!   下の行の位置へ書く。
//! - 書くのに失敗した呼び出しは、何も書かなかったことになる。

use sake_image::jpeg_write::Custom;
use sake_image::{Size, jpeg_write, png_write};
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::portable::DoubleBits;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::answering::{Stop, foreign, given, settled, stepped};
use crate::cases::WindowscodecsCase;
use crate::object::Object;
use crate::refusal::Refusal;

use super::bmp;
use super::options::Settings;
use super::asking::{copied, Next, Notice, State, Stepped, Supplied, Wanted, finished, mismatched, only_null, unmeasured};
use super::{Chosen, Container, Draft, Stage};

#[cfg(test)]
mod tests;

impl State<'_> {
    /// 作りかけの絵 `this` に、NULL しか測っていない引数 `given` を渡した答え。
    fn absent_source(&mut self, this: ComObject, given: u32) -> Result<Answer, Halt> {
        let mut owned = self.owner(this.0)?;
        if let Err(refusal) = owned.stage().and_then(|stage| stage.draft().map(|_| ())) {
            return settled(Err(Stop::Refused(refusal)));
        }
        only_null(given)
    }

    /// `this` の絵の段階に `change` をする。
    fn staged(&mut self, this: u32, change: impl FnOnce(&mut Stage) -> Result<(), Stop>) -> Result<Answer, Halt> {
        let mut owned = self.owner(this)?;
        settled(owned.stage().map_err(Stop::Refused).and_then(change))
    }
}

/// IWICBitmapFrameEncode::Initialize。設定の入れ物の値は、ここで読み取る。
///
/// # 契約
/// - 拒む: 絵でない物と、設定の入れ物でないポインタは `NotWicObject` で止まる
/// - 後: 二度目は WRONGSTATE、違う形式のエンコーダーの入れ物は E_INVALIDARG、ほかは [`Bag::settings`] の答え。NULL は既定の
///   設定 @test(sake::guests wicencbag::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::frame::tests::a_frame_takes_its_size_and_palette)
pub fn initialize(mut state: State<'_>, (this, options): (ComObject, ComObject)) -> Result<Answer, Halt> {
    let mut owned = state.owner(this.0)?;
    let container = owned.encoding.container;
    if let Err(refusal) = owned.stage().and_then(|stage| stage.blank()) {
        return settled(Err(Stop::Refused(refusal)));
    }
    let mut arrays = false;
    let read = if options.0 == 0 {
        Ok((Settings::default(), Custom::default()))
    } else {
        let Some(Object::Options(bag)) = state.objects.kind_ref(options.0) else { return Err(foreign()) };
        arrays = bag.holds_arrays();
        if bag.container == container { bag.settings().and_then(|settings| Ok((settings, bag.tables()?))) } else { Err(Refusal::InvalidArgument) }
    };
    let answer = match read {
        Ok((settings, tables)) => state.staged(this.0, |stage| Ok(stage.open(settings, tables)?)),
        Err(refusal) => settled(Err(Stop::Refused(refusal))),
    };
    copied(answer, arrays)
}

/// IWICBitmapFrameEncode::SetSize。
///
/// # 契約
/// - 拒む: 絵でない物は `NotWicObject` で止まる
/// - 後: 書いた後は WRONGSTATE、0 の辺は E_INVALIDARG、PNG と GIF の 65535、JPEG の 65500 を超える辺は IMAGESIZEOUTOFRANGE。ほかは大きさを覚える @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::frame::tests::a_frame_takes_its_size_and_palette)
pub fn set_size(mut state: State<'_>, (this, width, height): (ComObject, DataLength, DataLength)) -> Result<Answer, Halt> {
    let container = state.owner(this.0)?.encoding.container;
    state.staged(this.0, |stage| {
        let draft = stage.draft()?.unwritten()?;
        given(width.0.min(height.0))?;
        if width.0.max(height.0) > container.largest_side() {
            return Err(Refusal::ImageSizeOutOfRange.into());
        }
        draft.size = Some(Size { width: width.0, height: height.0 });
        Ok(())
    })
}

/// IWICBitmapFrameEncode::SetResolution。
///
/// # 契約
/// - 拒む: 絵でない物は `NotWicObject` で止まる
/// - 後: 書いた後は WRONGSTATE、入れ物の解像度にできない値があれば E_INVALIDARG。ほかは BMP と PNG は 1 メートル、JPEG は 1 インチの画素数を覚える。GIF はどこにも書かない @test(sake::guests wicencgif::the_default_host_matches_windows) @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::frame::tests::a_frame_takes_its_size_and_palette)
pub fn set_resolution(mut state: State<'_>, (this, x, y): (ComObject, DoubleBits, DoubleBits)) -> Result<Answer, Halt> {
    let [x, y] = [x, y].map(|bits| f64::from_bits(bits.0));
    let container = state.owner(this.0)?.encoding.container;
    // 非数の解像度は、PNG と JPEG の書き手の答えを測っていない。
    if matches!(container, Container::Png | Container::Jpeg) && (x.is_nan() || y.is_nan()) {
        return Err(unmeasured());
    }
    let [x, y] = [x, y].map(|per_inch| match container {
        Container::Bmp => bmp::per_metre(per_inch),
        Container::Png => png_write::per_metre(per_inch),
        Container::Jpeg => jpeg_write::density(per_inch).map(u32::from),
        // GIF は解像度を書かないが、単精度の ε に足りない値は断る。非数は受け取る。
        Container::Gif => if per_inch.is_nan() { Some(0) } else { jpeg_write::density(per_inch).map(u32::from) },
    });
    state.staged(this.0, |stage| {
        let draft = stage.draft()?.unwritten()?;
        let (Some(x), Some(y)) = (x, y) else { return Err(Refusal::InvalidArgument.into()) };
        draft.density = Some([x, y]);
        Ok(())
    })
}

/// IWICBitmapFrameEncode::SetPalette。色は呼んだときに写す。
///
/// # 契約
/// - 拒む: 絵でない物とパレットでないポインタは `NotWicObject` で止まる
/// - 後: 書いた後は WRONGSTATE、NULL は E_INVALIDARG、色の無いパレットは NOTINITIALIZED @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::frame::tests::a_frame_takes_its_size_and_palette)
pub fn set_palette(mut state: State<'_>, (this, palette): (ComObject, ComObject)) -> Result<Answer, Halt> {
    let colors = if palette.0 == 0 {
        None
    } else {
        let Some(Object::Palette(held)) = state.objects.kind_ref(palette.0) else { return Err(foreign()) };
        Some(held.colors().to_vec())
    };
    state.staged(this.0, |stage| {
        let draft = stage.draft()?.unwritten()?;
        let colors = colors.ok_or(Refusal::InvalidArgument)?;
        if colors.is_empty() {
            return Err(Refusal::NotInitialized.into());
        }
        draft.colors = colors;
        Ok(())
    })
}

/// IWICBitmapFrameEncode::SetColorContexts。
///
/// # 契約
/// - 拒む: 絵でない物は `NotWicObject`、0 個と NULL のほかは `EncoderArgument` で止まる
/// - 後: Initialize の前は NOTINITIALIZED、後は E_INVALIDARG @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::frame::tests::a_frame_takes_its_size_and_palette)
pub fn set_color_contexts(mut state: State<'_>, (this, count, contexts): (ComObject, DataLength, Va)) -> Result<Answer, Halt> {
    if count.0 != 0 {
        return Err(unmeasured());
    }
    state.absent_source(this, contexts.get())
}

/// IWICBitmapFrameEncode::SetThumbnail。
///
/// # 契約
/// - 拒む: 絵でない物は `NotWicObject`、NULL でない源は `EncoderArgument` で止まる
/// - 後: Initialize の前は NOTINITIALIZED、後は E_INVALIDARG @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::frame::tests::a_frame_takes_its_size_and_palette)
pub fn set_thumbnail(mut state: State<'_>, (this, source): (ComObject, ComObject)) -> Result<Answer, Halt> {
    state.absent_source(this, source.0)
}

/// IWICBitmapFrameEncode::GetMetadataQueryWriter。
///
/// # 契約
/// - 拒む: 絵でない物は `NotWicObject` で止まる
/// - 後: Initialize の前は NOTINITIALIZED、後は UNSUPPORTEDOPERATION。出力先は変えない @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::frame::tests::a_frame_takes_its_size_and_palette)
pub fn get_metadata_query_writer(mut state: State<'_>, (this, _out): (ComObject, Va)) -> Result<Answer, Halt> {
    let mut owned = state.owner(this.0)?;
    // PNG と JPEG と GIF は書き手を返す (測っていない)。
    if owned.encoding.container != Container::Bmp && owned.stage().is_ok_and(|stage| stage.draft().is_ok()) {
        return Err(Halt::Refused(WindowscodecsCase::UnmeasuredEncoder.into()));
    }
    state.staged(this.0, |stage| {
        stage.draft()?;
        Err(Refusal::UnsupportedOperation.into())
    })
}

/// IWICBitmapFrameEncode::Commit。
pub struct Commit;

impl Operation for Commit {
    type Args = (ComObject,);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 絵でない物は `NotWicObject` で止まる
    /// - 後: エンコーダーを Commit した後は WRONGSTATE、ほかは [`Stage::commit`] の答え。GIF は画素を書くことを頼み、ほかは何も
    ///   書かない @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake::guests wicencgif::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::frame::tests::a_frame_takes_its_size_and_palette)
    fn start(mut state: State<'_>, (this,): Self::Args) -> Stepped {
        let mut owned = state.owner(this.0)?;
        if let Err(refusal) = owned.stage().and_then(Stage::commit) {
            return settled(Err(Stop::Refused(refusal))).map(Step::Done);
        }
        let encoder = owned.encoder;
        let Some(bytes) = owned.encoding.pixels() else { return Ok(finished()) };
        let tap = owned.encoding.sink().map_err(|_| mismatched())?;
        owned.encoding.failed = true;
        Ok(Step::Ask(Wanted::Append { tap, bytes }, Next::FrameClosed(encoder)))
    }

    /// # 契約
    /// - 後: S_OK @test(sake::guests wicencgif::the_default_host_matches_windows)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        let (Next::FrameClosed(encoder), Supplied::Done) = (next, supplied) else { return Err(mismatched()) };
        state.encoding(encoder)?.failed = false;
        Ok(finished())
    }
}

/// IWICBitmapFrameEncode::SetPixelFormat。
pub struct SetPixelFormat;

impl Operation for SetPixelFormat {
    type Args = (ComObject, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 絵でない物は `NotWicObject` で止まる。読み書きできなければ access violation
    /// - 後: 書いた後は WRONGSTATE、NULL は E_INVALIDARG。ほかは [`Chosen::negotiated`] の形式を覚えて、その GUID を書き戻す @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::frame::tests::the_chosen_format_is_written_back)
    fn start(mut state: State<'_>, (this, format): Self::Args) -> Stepped {
        let mut owned = state.owner(this.0)?;
        let container = owned.encoding.container;
        let open = owned.stage().and_then(|stage| stage.draft().and_then(Draft::unwritten).map(|_| ()));
        if let Err(refusal) = open.and_then(|()| given(format.get())) {
            return settled(Err(Stop::Refused(refusal))).map(Step::Done);
        }
        let pixel = Chosen::negotiated(container, state.guest.read::<16>(format)?);
        state.guest.write(format, &pixel.guid())?;
        let mut owned = state.owner(this.0)?;
        stepped((|| {
            owned.stage()?.draft()?.pixel = Some(pixel);
            Ok(Step::Ask(Wanted::Notice(Notice::Format), Next::Noticed(None)))
        })())
    }

    /// # 契約
    /// - 後: S_OK @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::frame::tests::the_chosen_format_is_written_back)
    fn resume(_: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        let (Next::Noticed(_), Supplied::Done) = (next, supplied) else { return Err(mismatched()) };
        Ok(finished())
    }
}
