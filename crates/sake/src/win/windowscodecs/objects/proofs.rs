//! 面と IID の対応の性質。Windows 実機との照合は guest/wicfactory.c と guest/wicwrap.c。

use super::{Face, IID_BITMAP, IID_CLIPPER, IID_COMPONENTS, IID_CONVERTER, IID_FACTORY, IID_FACTORY2, IID_LOCK, IID_PALETTE, IID_SCALER, IID_SOURCE, IID_TURNER, Object, same, wanted};
use crate::win::ole32::com::IID_IUNKNOWN;
use crate::win::windowscodecs::scaler::State;
use crate::win::windowscodecs::transform::Turning;

/// 作ったときの面と、その IID。
const MAIN: [(Face, [u8; 16]); 8] = [
    (Face::Factory, IID_FACTORY),
    (Face::Palette, IID_PALETTE),
    (Face::Bitmap, IID_BITMAP),
    (Face::Lock, IID_LOCK),
    (Face::Converter, IID_CONVERTER),
    (Face::Clipper, IID_CLIPPER),
    (Face::Turner, IID_TURNER),
    (Face::Scaler, IID_SCALER),
];

/// 全ての面で: 自分の IID には自分が、IUnknown には必ず何かが答え、他の物の IID には答えない。
#[kani::proof]
#[kani::unwind(17)]
fn wic_faces_answer_themselves() {
    let (a, b): (usize, usize) = (kani::any(), kani::any());
    kani::assume(a < MAIN.len() && b < MAIN.len());
    let (face, _) = MAIN[a];
    let (_, iid) = MAIN[b];
    assert_eq!(wanted(face, iid).ok(), Some((a == b).then_some(face)));
    assert_eq!(same(face, MAIN[b].0), a == b);
    let factory = face == Face::Factory;
    assert_eq!(wanted(face, IID_IUNKNOWN).ok(), Some(Some(if factory { Face::Factory } else { Face::Unknown })));
    assert_eq!(wanted(face, IID_COMPONENTS).ok(), Some(factory.then_some(Face::Factory)));
    assert_eq!(wanted(face, IID_FACTORY2).ok(), Some(factory.then_some(Face::Factory2)));
    let picture = matches!(face, Face::Bitmap | Face::Converter | Face::Clipper | Face::Turner | Face::Scaler);
    assert_eq!(wanted(face, IID_SOURCE).ok(), Some(picture.then_some(face)));
    assert!(Object::Factory.face() == Face::Factory && Object::Scaler(State::New).face() == Face::Scaler);
    assert!(Object::Clipper(None).face() == Face::Clipper && Object::Turner(Turning::New).face() == Face::Turner);
}
