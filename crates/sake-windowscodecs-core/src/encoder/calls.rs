//! IWICImagingFactory::CreateEncoder と IWICBitmapEncoder の方法。物を作ること、流れを持つこと、最後のエラーは殻で、
//! [`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicencbmp.golden) で測った。

use sake_num::guid;
use sake_winapi::args::{ComObject, DataLength, EnumNumber};
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::answering::{Stop, foreign, given, put, settled, stepped};
use crate::cases::WindowscodecsCase;
use crate::guestly::pointed;
use crate::object::Object;
use crate::refusal::Refusal;

use super::{Container, Setup, gif};
use super::asking::{Stepped, finished, mismatched, only_null, unmeasured};

pub use super::asking::{Next, Notice, Noticed, State, Supplied, Wanted};

#[cfg(test)]
mod tests;

/// GUID_ContainerFormatBmp。
const BMP: [u8; 16] = guid(0x0AF1D87E_FCFE_4188_BDEB_A7906471CBE3);
/// GUID_ContainerFormatPng。
const PNG: [u8; 16] = guid(0x1B7CFAF4_713F_473C_BBCD_6137425FAEAF);
/// GUID_ContainerFormatJpeg。
const JPEG: [u8; 16] = guid(0x19E4A5AA_5662_4FC5_A0C0_1758028E1057);
/// GUID_ContainerFormatGif。
const GIF: [u8; 16] = guid(0x1F8A5601_7D4D_4CBD_9C82_1BC8D4EEB9A5);
/// 書き手が在りうる、ほかの入れ物 (TIFF・ICO・WMP・DDS・HEIF・WebP)。
const OTHER_CONTAINERS: [[u8; 16]; 6] = [
    guid(0x163BCC30_E2E9_4F0B_961D_A3E9FDB788A3),
    guid(0xA3A860C4_338F_4C17_919A_FBA4B5628F21),
    guid(0x57A37CAA_367A_4540_916B_F183C5093A4B),
    guid(0x9967CB95_2E85_4AC8_8CA2_83D7CCD425C9),
    guid(0xE1E62521_6787_405B_A339_500715B5763F),
    guid(0xE094B0E2_67F2_45B3_B0EA_115337CA7CF3),
];

/// IWICImagingFactory::CreateEncoder。
pub struct CreateEncoder;

impl Operation for CreateEncoder {
    type Args = (ComObject, Va, Va, WordOut);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 工場でない物は `NotWicObject`、BMP・PNG・JPEG・GIF のほかの書き手の在りうる入れ物は `UnmeasuredEncoder` で止まる
    /// - 後: 出力先と入れ物の NULL は E_INVALIDARG、知らない入れ物は COMPONENTNOTFOUND。作り手の指定は選ぶのに使わない @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::only_the_bitmap_container_gets_an_encoder)
    fn start(mut state: State<'_>, (this, container, _vendor, out): Self::Args) -> Stepped {
        if !matches!(state.objects.kind_ref(this.0), Some(Object::Factory)) {
            return Err(foreign());
        }
        if container.get() == 0 || out.at().get() == 0 {
            return settled(Err(Stop::Refused(Refusal::InvalidArgument))).map(Step::Done);
        }
        let container = state.guest.read::<16>(container)?;
        if OTHER_CONTAINERS.contains(&container) {
            return Err(Halt::Refused(WindowscodecsCase::UnmeasuredEncoder.into()));
        }
        let container = match container {
            BMP => Container::Bmp,
            PNG => Container::Png,
            JPEG => Container::Jpeg,
            GIF => Container::Gif,
            _ => return settled(Err(Stop::Refused(Refusal::ComponentNotFound))).map(Step::Done),
        };
        Ok(Step::Ask(Wanted::Notice(Notice::Encoder), Next::Making(container, out)))
    }

    /// # 契約
    /// - 拒む: 出力先へ書けなければ access violation
    /// - 後: エンコーダーを作り、そのポインタを書いて S_OK @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::only_the_bitmap_container_gets_an_encoder)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Making(container, out), Supplied::Done) => Ok(Step::Ask(Wanted::Encoder(container), Next::Made(out))),
            (Next::Made(out), Supplied::Made(address)) => {
                pointed(&mut state.guest, out, address)?;
                Ok(finished())
            }
            _ => Err(mismatched()),
        }
    }
}

/// IWICBitmapEncoder::Initialize。
pub struct Initialize;

impl Operation for Initialize {
    type Args = (ComObject, ComObject, EnumNumber);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: エンコーダーでない物は `NotWicObject` で止まる
    /// - 後: [`Encoding::admit`] で断るか、流れを持つことを頼む @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::the_stream_is_attached_once)
    fn start(mut state: State<'_>, (this, stream, cache): Self::Args) -> Stepped {
        let admitted = state.encoding(this.0)?.admit(stream, cache);
        match admitted {
            Ok(()) => Ok(Step::Ask(Wanted::Attach { stream: stream.0 }, Next::Attached(this.0))),
            Err(refusal) => settled(Err(Stop::Refused(refusal))).map(Step::Done),
        }
    }

    /// # 契約
    /// - 後: 持った流れを書き先にして S_OK @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::the_stream_is_attached_once)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        let (Next::Attached(this), Supplied::Attached(tap)) = (next, supplied) else { return Err(mismatched()) };
        state.encoding(this)?.setup = Setup::Writing(tap);
        Ok(finished())
    }
}

/// IWICBitmapEncoder::CreateNewFrame。
pub struct CreateNewFrame;

impl Operation for CreateNewFrame {
    type Args = (ComObject, WordOut, WordOut);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: エンコーダーでない物は `NotWicObject` で止まる
    /// - 後: 絵の出力先の NULL は E_INVALIDARG、[`Encoding::room_for_frame`] の拒みはその答え。断るときは出力先を変えない @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::one_frame_is_made)
    fn start(mut state: State<'_>, (this, frame, bag): Self::Args) -> Stepped {
        let room = state.encoding(this.0)?.room_for_frame();
        stepped((|| {
            given(frame.at().get())?;
            room?;
            Ok(Step::Ask(Wanted::Notice(Notice::Frame), Next::Framing { encoder: this.0, frame, bag }))
        })())
    }

    /// # 契約
    /// - 拒む: 出力先へ書けなければ access violation
    /// - 後: 絵と、出力先が NULL でなければ入れ物を作って書き、S_OK @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::one_frame_is_made)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Framing { encoder, frame, bag }, Supplied::Done) => Ok(Step::Ask(Wanted::Frame { encoder, bag: bag.at().get() != 0 }, Next::Framed { frame, bag })),
            (Next::Framed { frame, bag }, Supplied::Framed { frame: made, bag: options }) => {
                pointed(&mut state.guest, frame, made)?;
                if bag.at().get() != 0 {
                    pointed(&mut state.guest, bag, options)?;
                }
                Ok(finished())
            }
            _ => Err(mismatched()),
        }
    }
}

/// IWICBitmapEncoder::Commit。
pub struct Commit;

impl Operation for Commit {
    type Args = (ComObject,);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: エンコーダーでない物は `NotWicObject` で止まる
    /// - 後: [`Encoding::commit`] の答え。PNG と JPEG は残りのファイルを書くことを頼む @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake::guests wicencpng::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::plain_answers)
    fn start(mut state: State<'_>, (this,): Self::Args) -> Stepped {
        let encoding = state.encoding(this.0)?;
        match encoding.commit() {
            Ok(None) => Ok(finished()),
            Ok(Some(bytes)) => {
                let tap = encoding.sink().map_err(|_| mismatched())?;
                let wanted = match encoding.container {
                    Container::Jpeg => Wanted::Offer { tap, bytes },
                    Container::Bmp | Container::Png | Container::Gif => Wanted::Append { tap, bytes },
                };
                Ok(Step::Ask(wanted, Next::Closed(this.0)))
            }
            Err(refusal) => settled(Err(Stop::Refused(refusal))).map(Step::Done),
        }
    }

    /// # 契約
    /// - 後: Commit 済みにして S_OK。GIF はその前に画面の大きさを書き直すことを頼む @test(sake::guests wicencpng::the_default_host_matches_windows) @test(sake::guests wicencgifc::the_default_host_matches_windows)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        // JPEG は、最後の書き込みを流れが受け取らなくても S_OK。
        let this = match (next, supplied) {
            (Next::Closed(this), Supplied::Done | Supplied::Lost) => {
                let encoding = state.encoding(this)?;
                if encoding.container == Container::Gif
                    && let Some(screen) = encoding.gif.screen()
                {
                    let tap = encoding.sink().map_err(|_| mismatched())?;
                    return Ok(Step::Ask(Wanted::Patch { tap, at: gif::SCREEN_AT, bytes: screen.to_vec() }, Next::Patched(this)));
                }
                this
            }
            (Next::Patched(this), Supplied::Done) => this,
            _ => return Err(mismatched()),
        };
        state.encoding(this)?.closed();
        Ok(finished())
    }
}

/// IWICBitmapEncoder::GetContainerFormat。
///
/// # 契約
/// - 拒む: エンコーダーでない物は `NotWicObject` で止まる。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG、ほかは入れ物の GUID を書いて S_OK @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::plain_answers)
pub fn get_container_format(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let guid = match state.encoding(this.0)?.container {
        Container::Bmp => BMP,
        Container::Png => PNG,
        Container::Jpeg => JPEG,
        Container::Gif => GIF,
    };
    settled(put(&mut state.guest, out, &guid))
}

/// IWICBitmapEncoder::SetColorContexts。
///
/// # 契約
/// - 拒む: エンコーダーでない物は `NotWicObject`、0 個と NULL のほかは `EncoderArgument` で止まる
/// - 後: E_INVALIDARG @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::plain_answers)
pub fn set_color_contexts(mut state: State<'_>, (this, count, contexts): (ComObject, DataLength, Va)) -> Result<Answer, Halt> {
    state.encoding(this.0)?;
    if count.0 != 0 {
        return Err(unmeasured());
    }
    only_null(contexts.get())
}

/// IWICBitmapEncoder::SetPalette。GIF のほかのパレットは絵が持つ。
///
/// # 契約
/// - 拒む: エンコーダーでない物と、GIF のパレットでないポインタは `NotWicObject` で止まる
/// - 後: GIF は流れを受け取る前なら NOTINITIALIZED、NULL は E_INVALIDARG、色の無いパレットは NOTINITIALIZED、ほかは色を覚える。
///   ほかの形式は NULL が E_INVALIDARG、ほかは UNSUPPORTEDOPERATION @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake::guests wicencgif::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::plain_answers)
pub fn set_palette(mut state: State<'_>, (this, palette): (ComObject, ComObject)) -> Result<Answer, Halt> {
    let encoding = state.encoding(this.0)?;
    if encoding.container != Container::Gif {
        return settled(given(palette.0).and(Err(Refusal::UnsupportedOperation)).map_err(Stop::Refused));
    }
    if let Err(refusal) = encoding.sink().and_then(|_| given(palette.0)) {
        return settled(Err(Stop::Refused(refusal)));
    }
    let Some(Object::Palette(held)) = state.objects.kind_ref(palette.0) else { return Err(foreign()) };
    let colors = held.colors().to_vec();
    if colors.is_empty() {
        return settled(Err(Stop::Refused(Refusal::NotInitialized)));
    }
    state.encoding(this.0)?.gif.palette(colors);
    settled(Ok(()))
}

/// IWICBitmapEncoder::SetThumbnail と SetPreview。
///
/// # 契約
/// - 拒む: エンコーダーでない物は `NotWicObject`、NULL でない源は `EncoderArgument` で止まる
/// - 後: E_INVALIDARG @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::plain_answers)
pub fn set_picture(mut state: State<'_>, (this, source): (ComObject, ComObject)) -> Result<Answer, Halt> {
    state.encoding(this.0)?;
    only_null(source.0)
}

/// IWICBitmapEncoder::GetMetadataQueryWriter。
///
/// # 契約
/// - 拒む: エンコーダーでない物は `NotWicObject`、GIF は書き手を返すので `UnmeasuredEncoder` で止まる
/// - 後: UNSUPPORTEDOPERATION。出力先は変えない @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::plain_answers)
pub fn get_metadata_query_writer(mut state: State<'_>, (this, _out): (ComObject, Va)) -> Result<Answer, Halt> {
    if state.encoding(this.0)?.container == Container::Gif {
        return Err(Halt::Refused(WindowscodecsCase::UnmeasuredEncoder.into()));
    }
    settled(Err(Stop::Refused(Refusal::UnsupportedOperation)))
}
