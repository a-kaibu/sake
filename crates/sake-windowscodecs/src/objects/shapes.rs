//! COM の面と、物の種類。

use super::*;

/// WIC の物のポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(crate) enum Face {
    /// IWICImagingFactory。
    #[save(1)]
    Factory,
    /// IWICImagingFactory2。
    #[save(2)]
    Factory2,
    /// 工場でない物の IUnknown。
    #[save(3)]
    Unknown,
    /// IWICPalette。
    #[save(4)]
    Palette,
    /// IWICBitmap。
    #[save(5)]
    Bitmap,
    /// IWICBitmapLock。
    #[save(6)]
    Lock,
    /// IWICFormatConverter。
    #[save(7)]
    Converter,
    /// IWICBitmapClipper。
    #[save(8)]
    Clipper,
    /// IWICBitmapFlipRotator。
    #[save(9)]
    Turner,
    /// IWICBitmapScaler。
    #[save(10)]
    Scaler,
    /// IWICStream (ISequentialStream・IStream も同じポインタ)。
    #[save(11)]
    Stream,
    /// IWICBitmapDecoder。
    #[save(12)]
    Decoder,
    /// デコーダーの、番目の絵の IWICBitmapFrameDecode (IWICBitmapSource も同じポインタ)。
    #[save(13)]
    Frame(#[save(1)] u32),
    /// デコーダーの、番目の絵の IUnknown。
    #[save(14)]
    FrameUnknown(#[save(1)] u32),
    /// IWICMetadataQueryReader。
    #[save(15)]
    Reader,
    /// メタデータの名前の IEnumString。
    #[save(16)]
    Names,
    /// IWICComponentInfo。
    #[save(17)]
    Info,
    /// 画素の形式の IWICPixelFormatInfo と IWICPixelFormatInfo2。
    #[save(18)]
    FormatInfo,
}

/// WIC の物の種類と状態。
#[derive(Debug, Save)]
pub(crate) enum Object {
    /// 工場。
    #[save(1)]
    Factory,
    /// パレット。
    #[save(2)]
    Palette(#[save(1)] Palette),
    /// ビットマップ。
    #[save(3)]
    Bitmap(#[save(1)] Bitmap),
    /// ビットマップの据え付け。
    #[save(4)]
    Lock(#[save(1)] Lock),
    /// 画素の形式の変換器。
    #[save(5)]
    Converter(#[save(1)] Converter),
    /// 切り抜き。
    #[save(6)]
    Clipper(#[save(1)] Option<Clipper>),
    /// 向きの変換。
    #[save(7)]
    Turner(#[save(1)] Turning),
    /// 大きさの変換。
    #[save(8)]
    Scaler(#[save(1)] State),
    /// 流れ (番号)。
    #[save(9)]
    Stream(#[save(1)] u32),
    /// 絵のファイルのデコーダーと、その絵。
    #[save(10)]
    Decoder(#[save(1)] Box<Decoding>),
    /// メタデータの読み手。
    #[save(11)]
    Reader(#[save(1)] MetaReader),
    /// メタデータの名前の並び。
    #[save(12)]
    Names(#[save(1)] Listing),
    /// 画素の形式の情報。
    #[save(13)]
    Info(#[save(1)] &'static Info),
    /// ゲストの作った源の上の切り抜き。
    #[save(14)]
    GuestClipper(#[save(1)] Clipper),
    /// ゲストの作った源の上の向きの変換。
    #[save(15)]
    GuestTurner(#[save(1)] foreign::Turner),
    /// ゲストの作った源の上の大きさの変換。
    #[save(16)]
    GuestScaler(#[save(1)] foreign::scale::Scaled),
    /// ゲストの作った源の上の、まだ写していないビットマップ。
    #[save(17)]
    GuestBitmap(#[save(1)] foreign::lazy::Lazy),
    /// ゲストの作った源の、向きを変えた写しの上の向きの変換。
    #[save(18)]
    GuestDirect(#[save(1)] foreign::direct::Direct),
    /// ゲストの作った源の写しのインターフェイスに任せた大きさの変換。
    #[save(19)]
    GuestDirectScaler(#[save(1)] foreign::direct::Direct),
}

impl Object {
    /// 物を作ったときに渡すポインタの種類。
    ///
    /// # 契約
    /// - 後: 物の種類ごとの面 @kani(wic_faces_answer_themselves)
    pub(crate) const fn face(&self) -> Face {
        match self {
            Object::Factory => Face::Factory,
            Object::Palette(_) => Face::Palette,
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
        }
    }

    /// 絵の源としての種類。
    ///
    /// # 契約
    /// - 後: ビットマップ、切り抜きと JPEG でない絵の他は `Filter` (絵の源でない物は源にならない) @test(sake::guests wicscaler::the_default_host_matches_windows)
    pub(crate) fn kind(&self) -> Kind {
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
            Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Converter(_) | Object::Turner(_) | Object::Scaler(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) => Kind::Filter,
        }
    }

    /// 物が持つ、ほかの WIC の物への参照 (数だけ並ぶ)。
    ///
    /// # 契約
    /// - 後: 物を消すときに減らすポインタ @test(sake::guests wicedge::the_default_host_matches_windows)
    pub(super) fn holds(&self) -> Vec<u32> {
        match self {
            // ゲストの作った源への参照は、Release がゲストを呼んで返す ([`release`])。
            Object::Factory | Object::Palette(_) | Object::Stream(_) | Object::Decoder(_) | Object::Info(_) | Object::Scaler(State::New | State::Refused(_)) | Object::Clipper(None) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Vec::new(),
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
