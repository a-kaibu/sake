//! 面と IID の対応。Windows 実機 (guest/wicfactory.golden・guest/wicwrap.golden) で測った。

use sake_num::guid;

use crate::cases::WindowscodecsCase;
use crate::decoder::state::IID_FRAME;
use crate::object::{Face, Object};
use crate::source::Objects;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// IID_IWICImagingFactory。
const IID_FACTORY: [u8; 16] = guid(0xEC5EC8A9_C395_4314_9C77_54D7A935FF70);
/// IID_IWICImagingFactory2。
const IID_FACTORY2: [u8; 16] = guid(0x7B816B45_1996_4476_B132_DE9E247C8AF0);
/// IID_IWICComponentFactory。
const IID_COMPONENTS: [u8; 16] = guid(0x412D0C3A_9650_44FA_AF5B_DD2A06C8E8FB);
/// IID_IWICBitmapDecoder。
const IID_DECODER: [u8; 16] = guid(0x9EDDE9E7_8DEE_47EA_99DF_E6FAF2ED44BF);
/// IID_IWICBitmapEncoder。
const IID_ENCODER: [u8; 16] = guid(0x00000103_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICBitmapFrameEncode。
const IID_ENCODE_FRAME: [u8; 16] = guid(0x00000105_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IPropertyBag2。
const IID_OPTIONS: [u8; 16] = guid(0x22F55882_280B_11D0_A8A9_00A0C90C2004);
/// IID_IWICPalette。
const IID_PALETTE: [u8; 16] = guid(0x00000040_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICColorContext。
const IID_COLOR: [u8; 16] = guid(0x3C613A02_34B2_44EA_9A7C_45AEA9C6FD6D);
/// IID_IWICBitmapSource。
const IID_SOURCE: [u8; 16] = guid(0x00000120_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICBitmap。
const IID_BITMAP: [u8; 16] = guid(0x00000121_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICBitmapLock。
const IID_LOCK: [u8; 16] = guid(0x00000123_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICFormatConverter。
const IID_CONVERTER: [u8; 16] = guid(0x00000301_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICBitmapScaler。
const IID_SCALER: [u8; 16] = guid(0x00000302_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICBitmapClipper。
const IID_CLIPPER: [u8; 16] = guid(0xE4FBCF03_223D_4E81_9333_D635556DD1B5);
/// IID_IWICBitmapFlipRotator。
const IID_TURNER: [u8; 16] = guid(0x5009834F_2D6A_41CE_9E1B_17C5AFF7A782);
/// Direct2D が絵の源に尋ねる、名前の無い三つの面の一つ目。
const IID_D2D_FIRST: [u8; 16] = guid(0xFA5B7BEF_AE88_47BD_BAB5_F0534C431601);
/// 二つ目。
const IID_D2D_SECOND: [u8; 16] = guid(0x449494BC_B468_4927_96D7_BA90D31AB505);
/// 三つ目。
const IID_D2D_LAST: [u8; 16] = guid(0x3D4C0C61_18A4_41E4_BD80_481A4FC9F464);
/// IID_IWICStream。
const IID_WICSTREAM: [u8; 16] = guid(0x135FF860_22B7_4DDF_B0F6_218F4F299A43);
/// IID_IEnumString。
const IID_STRINGS: [u8; 16] = guid(0x00000101_0000_0000_C000_000000000046);
/// IID_IWICMetadataQueryReader。
const IID_READER: [u8; 16] = guid(0x30989668_E1C9_4597_B395_458EEDB808DF);
/// IID_IWICComponentInfo。
const IID_COMPONENT_INFO: [u8; 16] = guid(0x23BC3F0A_698B_4357_886B_F24D50671334);
/// IID_IWICPixelFormatInfo。
const IID_FORMAT_INFO: [u8; 16] = guid(0xE8EDA601_3D48_431A_AB44_69059BE88BBE);
/// IID_IWICPixelFormatInfo2。
const IID_FORMAT_INFO2: [u8; 16] = guid(0xA9DB33A2_AF5F_43C7_B679_74F5984B5AA4);
/// IID_IWICBitmapCodecInfo。
const IID_CODEC_INFO: [u8; 16] = guid(0xE87A44C4_B76E_4C47_8B09_298EB12A2714);
/// IID_IUnknown。
const IID_IUNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);
/// IID_IStream。
const IID_ISTREAM: [u8; 16] = guid(0x0000000C_0000_0000_C000_000000000046);
/// IID_ISequentialStream。
const IID_ISEQUENTIAL_STREAM: [u8; 16] = guid(0x0C733A30_2A1C_11CE_ADE5_00AA0044773D);

/// 番地 `this` の物に IID `iid` を尋ねたときに答える面。
///
/// # 契約
/// - 拒む: WIC の物でないポインタは `NotWicObject`、測っていない IID は `UnmeasuredInterface`
/// - 後: 絵のポインタには絵の面が答える。答えないと測った IID は `None` @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake_windowscodecs_core::object::faces::tests::a_pointer_answers_its_own_face)
pub fn answering(objects: &Objects, this: u32, iid: [u8; 16]) -> Result<Option<Face>, WindowscodecsCase> {
    let object = objects.kind_ref(this).ok_or(WindowscodecsCase::NotWicObject)?;
    let main = match objects.face_at(this) {
        Some(Face::Frame(number) | Face::FrameUnknown(number)) => Face::Frame(number),
        _ => object.face(),
    };
    if let Object::Decoder(decoding) = object
        && decoding.denies(main != Face::Decoder, iid)?
    {
        return Ok(None);
    }
    wanted(main, iid)
}

/// 作ったときの面が `main` の物が、IID `iid` に答える面。
///
/// # 契約
/// - 拒む: 測っていない IID は `UnmeasuredInterface`
/// - 後: 答える面。答えないと測った IID は `None` @kani(wic_faces_answer_themselves) @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
pub fn wanted(main: Face, iid: [u8; 16]) -> Result<Option<Face>, WindowscodecsCase> {
    let asked = match iid {
        IID_IUNKNOWN => {
            if let Face::Frame(number) = main {
                return Ok(Some(Face::FrameUnknown(number)));
            }
            // 工場と名前の並びは IUnknown も同じポインタ。
            return Ok(Some(if matches!(main, Face::Factory | Face::Names) { main } else { Face::Unknown }));
        }
        IID_COMPONENTS | IID_FACTORY => Face::Factory,
        IID_FACTORY2 => return Ok(if matches!(main, Face::Factory) { Some(Face::Factory2) } else { None }),
        IID_SOURCE => {
            return Ok(match main {
                Face::Bitmap | Face::Converter | Face::Clipper | Face::Turner | Face::Scaler | Face::Frame(_) => Some(main),
                Face::Factory | Face::Factory2 | Face::Unknown | Face::Palette | Face::Lock | Face::Stream | Face::Decoder | Face::FrameUnknown(_) | Face::Reader | Face::Names | Face::Info | Face::FormatInfo | Face::ColorContext | Face::Encoder | Face::EncodeFrame | Face::Options => None,
            });
        }
        IID_PALETTE => Face::Palette,
        IID_ENCODER => Face::Encoder,
        IID_ENCODE_FRAME => Face::EncodeFrame,
        IID_OPTIONS => Face::Options,
        IID_COLOR => Face::ColorContext,
        IID_BITMAP => Face::Bitmap,
        IID_LOCK => Face::Lock,
        IID_CONVERTER => Face::Converter,
        IID_SCALER => Face::Scaler,
        IID_CLIPPER => Face::Clipper,
        IID_TURNER => Face::Turner,
        IID_DECODER => Face::Decoder,
        IID_READER => Face::Reader,
        IID_STRINGS => Face::Names,
        IID_FRAME => return Ok(if matches!(main, Face::Frame(_)) { Some(main) } else { None }),
        // 部品の情報でない物は、どれもこの四つを尋ねて測っていない。
        IID_COMPONENT_INFO | IID_FORMAT_INFO | IID_FORMAT_INFO2 | IID_CODEC_INFO if !matches!(main, Face::Info) => return Err(WindowscodecsCase::UnmeasuredInterface),
        IID_COMPONENT_INFO => Face::Info,
        IID_FORMAT_INFO | IID_FORMAT_INFO2 => return Ok(Some(Face::FormatInfo)),
        IID_CODEC_INFO => return Ok(None),
        IID_WICSTREAM | IID_ISTREAM | IID_ISEQUENTIAL_STREAM => Face::Stream,
        // Direct2D の CreateBitmapFromWicBitmap が尋ねる面。絵の源はどれも答えない (guest/d2dwic.golden)。
        IID_D2D_FIRST | IID_D2D_SECOND | IID_D2D_LAST if matches!(main, Face::Bitmap | Face::Converter | Face::Scaler | Face::Clipper | Face::Turner) => return Ok(None),
        _ => return Err(WindowscodecsCase::UnmeasuredInterface),
    };
    Ok(if main == asked { Some(main) } else { None })
}
