//! COM の面と、物の種類。

use crate::encoder::options::Bag;
use crate::color::ColorContext;
use sake_image::{Container, Palette};
use sake_save::Save;

use crate::bitmap::{Bitmap, Lock};
use crate::converting::Converter;
use crate::decoder::state::Decoding;
use crate::encoder::{Encoding, FrameId};
use crate::foreign::{self, Direct, Lazy, Scaled};
use crate::holds::Kind;
use crate::metadata::state::{Listing, MetaReader};
use crate::scaling::State;
use crate::turning::{Clipper, Turning};

/// WIC の物のポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Face {
    /// IWICImagingFactory。
    Factory,
    /// IWICImagingFactory2。
    Factory2,
    /// 工場でない物の IUnknown。
    Unknown,
    /// IWICPalette。
    Palette,
    /// IWICBitmap。
    Bitmap,
    /// IWICBitmapLock。
    Lock,
    /// IWICFormatConverter。
    Converter,
    /// IWICBitmapClipper。
    Clipper,
    /// IWICBitmapFlipRotator。
    Turner,
    /// IWICBitmapScaler。
    Scaler,
    /// IWICStream (ISequentialStream・IStream も同じポインタ)。
    Stream,
    /// IWICBitmapDecoder。
    Decoder,
    /// デコーダーの、番目の絵の IWICBitmapFrameDecode (IWICBitmapSource も同じポインタ)。
    Frame(u32),
    /// デコーダーの、番目の絵の IUnknown。
    FrameUnknown(u32),
    /// IWICMetadataQueryReader。
    Reader,
    /// メタデータの名前の IEnumString。
    Names,
    /// IWICComponentInfo。
    Info,
    /// 画素の形式の IWICPixelFormatInfo と IWICPixelFormatInfo2。
    FormatInfo,
    /// IWICColorContext。
    ColorContext,
    /// IWICBitmapEncoder。
    Encoder,
    /// IWICBitmapFrameEncode。
    EncodeFrame,
    /// 絵の設定の IPropertyBag2。
    Options,
}

/// WIC の物の種類と状態。
#[derive(Debug, Save)]
pub enum Object {
    /// 工場。
    Factory,
    /// パレット。
    Palette(Palette),
    /// 色のコンテキスト。
    ColorContext(ColorContext),
    /// ビットマップ。
    Bitmap(Bitmap),
    /// ビットマップの据え付け。
    Lock(Lock),
    /// 画素の形式の変換器。
    Converter(Converter),
    /// 切り抜き。
    Clipper(Option<Clipper>),
    /// 向きの変換。
    Turner(Turning),
    /// 大きさの変換。
    Scaler(State),
    /// 流れ (番号)。
    Stream(u32),
    /// 絵のファイルのデコーダーと、その絵。
    Decoder(Box<Decoding>),
    /// メタデータの読み手。
    Reader(MetaReader),
    /// メタデータの名前の並び。
    Names(Listing),
    /// 画素の形式の情報。
    Info([u8; 16]),
    /// ゲストの作った源の上の切り抜き。
    GuestClipper(Clipper),
    /// ゲストの作った源の上の向きの変換。
    GuestTurner(foreign::Turner),
    /// ゲストの作った源の上の大きさの変換。
    GuestScaler(Scaled),
    /// ゲストの作った源の上の、まだ写していないビットマップ。
    GuestBitmap(Lazy),
    /// ゲストの作った源の、向きを変えた写しの上の向きの変換。
    GuestDirect(Direct),
    /// ゲストの作った源の写しのインターフェイスに任せた大きさの変換。
    GuestDirectScaler(Direct),
    /// 絵のファイルのエンコーダー。
    Encoder(Box<Encoding>),
    /// エンコーダーの作る絵。
    EncodeFrame(FrameId),
    /// 絵の設定の入れ物。
    Options(Bag),
}

impl Object {
    /// 物を作ったときに渡すポインタの種類。
    ///
    /// # 契約
    /// - 後: 物の種類ごとの面 @kani(wic_faces_answer_themselves)
    #[must_use]
    pub const fn face(&self) -> Face {
        match self {
            Object::Factory => Face::Factory,
            Object::Palette(_) => Face::Palette,
            Object::ColorContext(_) => Face::ColorContext,
            Object::Bitmap(_) | Object::GuestBitmap(_) => Face::Bitmap,
            Object::Lock(_) => Face::Lock,
            Object::Converter(_) => Face::Converter,
            Object::Clipper(_) | Object::GuestClipper(_) => Face::Clipper,
            Object::Turner(_) | Object::GuestTurner(_) | Object::GuestDirect(_) => Face::Turner,
            Object::Scaler(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) => Face::Scaler,
            Object::Stream(_) => Face::Stream,
            Object::Decoder(_) => Face::Decoder,
            Object::Reader(_) => Face::Reader,
            Object::Names(_) => Face::Names,
            Object::Info(_) => Face::Info,
            Object::Encoder(_) => Face::Encoder,
            Object::EncodeFrame(_) => Face::EncodeFrame,
            Object::Options(_) => Face::Options,
        }
    }

    /// 絵の源としての種類。
    ///
    /// # 契約
    /// - 後: ビットマップ、切り抜きと JPEG でない絵の他は `Filter` (絵の源でない物は源にならない) @test(sake::guests wicscaler::the_default_host_matches_windows)
    #[must_use]
    pub fn kind(&self) -> Kind {
        match self {
            Object::Bitmap(_) | Object::GuestBitmap(_) => Kind::Bitmap,
            Object::Clipper(_) => Kind::Clipper,
            Object::Decoder(decoding) => {
                if decoding.file.container == Container::Jpeg {
                    Kind::Filter
                } else {
                    Kind::Clipper
                }
            }
            Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Converter(_) | Object::Turner(_) | Object::Scaler(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::ColorContext(_) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::Encoder(_) | Object::EncodeFrame(_) | Object::Options(_) => Kind::Filter,
        }
    }

    /// 物が持つ、ほかの WIC の物への参照 (数だけ並ぶ)。
    ///
    /// # 契約
    /// - 後: 物を消すときに減らすポインタ @test(sake::guests wicedge::the_default_host_matches_windows)
    #[must_use]
    pub fn holds(&self) -> Vec<u32> {
        match self {
            // ゲストの作った源への参照は、Release がゲストを呼んで返す (DLL の Release)。
            Object::Factory | Object::Palette(_) | Object::Stream(_) | Object::Decoder(_) | Object::Info(_) | Object::ColorContext(_) | Object::Scaler(State::New | State::Refused(_)) | Object::Clipper(None) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) | Object::Encoder(_) | Object::Options(_) => Vec::new(),
            Object::EncodeFrame(frame) => vec![frame.encoder],
            Object::Bitmap(bitmap) => bitmap.holds(),
            Object::Lock(lock) => vec![lock.bitmap()],
            Object::Converter(converter) => converter.holds(),
            Object::Clipper(Some(clipper)) => vec![clipper.source],
            Object::Turner(turning) => turning.holds(),
            Object::Scaler(State::Ready(scaling)) => scaling.holds(),
            Object::Reader(reader) => vec![reader.source.owner],
            Object::Names(listing) => if listing.copied { Vec::new() } else { vec![listing.source.owner] },
        }
    }
}

pub mod calls;
pub mod faces;
pub mod releasing;

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Face, Object};

    proptest! {
        #[test]
        fn an_object_shows_the_face_of_its_kind(iid in any::<[u8; 16]>(), number in any::<u32>()) {
            prop_assert_eq!(Object::Info(iid).face(), Face::Info);
            prop_assert_eq!(Object::Stream(number).face(), Face::Stream);
            prop_assert_eq!(Object::Factory.face(), Face::Factory);
        }
    }
}
