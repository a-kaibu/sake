//! 面と IID の対応の性質。Windows 実機との照合は guest/wicfactory.c と guest/wicwrap.c。

use super::{Face, IID_BITMAP, IID_CLIPPER, IID_COMPONENTS, IID_CODEC_INFO, IID_COMPONENT_INFO, IID_CONVERTER, IID_DECODER, IID_FACTORY, IID_FACTORY2, IID_FORMAT_INFO, IID_FORMAT_INFO2, IID_FRAME, IID_LOCK, IID_PALETTE, IID_READER, IID_SCALER, IID_SOURCE, IID_STRINGS, IID_TURNER, Object, wanted};
use crate::win::ole32::com::IID_IUNKNOWN;
use crate::win::windowscodecs::scaler::State;
use crate::win::windowscodecs::transform::Turning;

/// 作ったときの面と、その IID。
const MAIN: [(Face, [u8; 16]); 12] = [
    (Face::Factory, IID_FACTORY),
    (Face::Palette, IID_PALETTE),
    (Face::Bitmap, IID_BITMAP),
    (Face::Lock, IID_LOCK),
    (Face::Converter, IID_CONVERTER),
    (Face::Clipper, IID_CLIPPER),
    (Face::Turner, IID_TURNER),
    (Face::Scaler, IID_SCALER),
    (Face::Decoder, IID_DECODER),
    (Face::Reader, IID_READER),
    (Face::Names, IID_STRINGS),
    (Face::Info, IID_COMPONENT_INFO),
];

/// 全ての面で: 自分の IID には自分が、IUnknown には必ず何かが答え、他の物の IID には答えない。
#[kani::proof]
#[kani::unwind(17)]
fn wic_faces_answer_themselves() {
    let (a, b): (usize, usize) = (kani::any(), kani::any());
    kani::assume(a < MAIN.len() && b < MAIN.len());
    let (face, _) = MAIN[a];
    let (_, iid) = MAIN[b];
    // 部品の情報の IID は、他の物では測っていないので止まる。
    let apart = iid == IID_COMPONENT_INFO && face != Face::Info;
    assert_eq!(wanted(face, iid).ok(), if apart { None } else { Some((a == b).then_some(face)) });
    for asked in [IID_FORMAT_INFO, IID_FORMAT_INFO2] {
        assert_eq!(wanted(face, asked).ok(), (face == Face::Info).then_some(Some(Face::FormatInfo)));
    }
    assert_eq!(wanted(face, IID_CODEC_INFO).ok(), (face == Face::Info).then_some(None));
    let factory = face == Face::Factory;
    assert_eq!(wanted(face, IID_IUNKNOWN).ok(), Some(Some(if factory || face == Face::Names { face } else { Face::Unknown })));
    assert_eq!(wanted(face, IID_COMPONENTS).ok(), Some(factory.then_some(Face::Factory)));
    assert_eq!(wanted(face, IID_FACTORY2).ok(), Some(factory.then_some(Face::Factory2)));
    let picture = matches!(face, Face::Bitmap | Face::Converter | Face::Clipper | Face::Turner | Face::Scaler);
    assert_eq!(wanted(face, IID_SOURCE).ok(), Some(picture.then_some(face)));
    assert!(Object::Factory.face() == Face::Factory && Object::Scaler(State::New).face() == Face::Scaler);
    assert!(Object::Clipper(None).face() == Face::Clipper && Object::Turner(Turning::New).face() == Face::Turner);
    // 絵は、どの番目でも自分の IWICBitmapFrameDecode と IWICBitmapSource が一つのポインタで、IUnknown は番目ごとに別。
    let frame = Face::Frame(kani::any());
    let Face::Frame(number) = frame else { unreachable!() };
    assert_eq!(wanted(frame, IID_FRAME).ok(), Some(Some(frame)));
    assert_eq!(wanted(frame, IID_SOURCE).ok(), Some(Some(frame)));
    assert_eq!(wanted(frame, IID_IUNKNOWN).ok(), Some(Some(Face::FrameUnknown(number))));
    assert_eq!(wanted(frame, iid).ok(), if iid == IID_COMPONENT_INFO { None } else { Some(None) });
    assert_eq!(wanted(face, IID_FRAME).ok(), Some(None));
}
