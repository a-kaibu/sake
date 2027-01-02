//! 絵の源を、物の表だけからたどる。
//!
//! 全て Windows 実機 (guest/wicedge.golden・guest/wicwrap.golden) で測った。源を持たずに源を読む物は、大きさ・形式・解像度を
//! 源から引き継ぐ。

use sake_image::{Container, Format, Picture, Size};
use sake_ole32_core::shared::SharedObjects;

use crate::answering::Stop;
use crate::bitmap::Pixels;
use crate::listed::Listed;
use crate::converting::Converter;
use crate::decoder::state::{Decoding, Tap};
use crate::object::{Face, Object};
use crate::refusal::Refusal;
use crate::scaling::State;
use crate::turning::Turning;

mod asking;
mod outer;
pub mod calls;
pub mod palettes;
pub mod pixels;
pub mod rows;
pub use asking::{Buffer, asked, placed};
pub(crate) use outer::own_facts;
pub use outer::guest_source;
#[cfg(test)]
mod tests;

/// WIC の物の表。
pub type Objects = SharedObjects<Face, Object>;

/// 絵の源の、画素を読まずに分かること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// 大きさ。
    pub size: Size,
    /// 画素の形式。
    pub format: Format,
    /// 横と縦の解像度 (double の小さい桁の語から)。
    pub resolution: [u32; 4],
}

/// 源をたどって答えられない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// 源の失敗。
    Refused(Refusal),
    /// ゲストの作った源に着いた。
    Foreign,
    /// 絵の源でない物。
    Stranger,
    /// デコーダーに無い絵。
    Missing,
}

impl From<Refusal> for Unread {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

/// ゲストが源として渡したポインタの大きさと形式が分からない訳。
pub(crate) struct Outside {
    /// 止まり方。
    pub(crate) stop: Stop,
    /// 部品の表を初めて引いた。
    pub(crate) first: bool,
}

/// ゲストが源として渡したポインタの大きさ・形式・解像度。初期化していない大きさの変換は部品の表を引いて断る。
pub(crate) fn looked_up(objects: &Objects, listed: &mut Listed, at: u32) -> Result<Facts, Outside> {
    if matches!(objects.kind_ref(at), Some(Object::Scaler(State::New))) {
        let first = listed.reach(Listed::Everything);
        return Err(Outside { stop: Stop::Refused(Refusal::ComponentNotFound), first });
    }
    let outside = match objects.kind_ref(at) {
        None => true,
        Some(Object::Bitmap(bitmap)) => bitmap.guest().is_some(),
        Some(_) => false,
    };
    if outside {
        return Err(Outside { stop: Stop::from(Unread::Foreign), first: false });
    }
    facts(objects, at).map_err(|unread| Outside { stop: Stop::from(unread), first: false })
}

/// 読んだ絵の大きさ・形式・解像度。
///
/// # 契約
/// - 後: 解像度は double の小さい桁の語から @test(sake_windowscodecs_core::source::tests::a_decoded_picture_tells_its_facts)
#[must_use]
pub fn facts_of(picture: &Picture) -> Facts {
    let [across, down] = picture.resolution.map(f64::to_le_bytes);
    let ([a, b, c, d, e, f, g, h], [i, j, k, l, m, n, o, p]) = (across, down);
    let resolution = [u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]), u32::from_le_bytes([i, j, k, l]), u32::from_le_bytes([m, n, o, p])];
    Facts { size: picture.size, format: picture.format, resolution }
}

/// デコーダーの `number` 番目の絵。
///
/// # 契約
/// - 拒む: 無い番目は `None`
/// - 後: その絵 @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::tests::a_decoded_picture_tells_its_facts)
#[must_use]
pub fn picture(decoding: &Decoding, number: u32) -> Option<&Picture> {
    decoding.file.pictures.get(usize::try_from(number).ok()?)
}

/// 番地 `at` の絵のデコーダーと番目。
///
/// # 契約
/// - 拒む: 絵のポインタでなければ `Stranger`
/// - 後: デコーダーの状態と絵の番目 @test(sake_windowscodecs_core::source::tests::only_frames_are_pictures)
pub fn framed(objects: &Objects, at: u32) -> Result<(&Decoding, u32), Unread> {
    match (objects.face_at(at), objects.kind_ref(at)) {
        (Some(Face::Frame(number)), Some(Object::Decoder(decoding))) => Ok((decoding, number)),
        _ => Err(Unread::Stranger),
    }
}

/// 番地 `at` の絵。
///
/// # 契約
/// - 拒む: 絵のポインタでなければ `Stranger`、デコーダーに無い番目は `Missing`
/// - 後: 絵 @test(sake_windowscodecs_core::source::tests::only_frames_are_pictures)
pub fn shot(objects: &Objects, at: u32) -> Result<&Picture, Unread> {
    let (decoding, number) = framed(objects, at)?;
    picture(decoding, number).ok_or(Unread::Missing)
}

/// 番地 `at` の絵の源の大きさ・形式・解像度。
///
/// # 契約
/// - 拒む: 物の表に無い番地とゲストの作った物は `Foreign`、絵の源でない物は `Stranger`、初期化していない物はその失敗
/// - 後: 源を読む物は源の値を引き継ぎ、切り抜きは矩形の大きさ、向きの変換は回した大きさと解像度、大きさの変換は出力の大きさと形式 @test(sake_windowscodecs_core::source::tests::wrappers_answer_from_their_sources)
pub fn facts(objects: &Objects, at: u32) -> Result<Facts, Unread> {
    match objects.kind_ref(at).ok_or(Unread::Foreign)? {
        Object::Bitmap(bitmap) => {
            let resolution = match bitmap.pixels {
                Pixels::Held(_) | Pixels::Section { .. } | Pixels::View(_) | Pixels::Guest(_) => bitmap.resolution,
                Pixels::Pending(source) => facts(objects, source)?.resolution,
            };
            Ok(Facts { size: bitmap.size, format: bitmap.format, resolution })
        }
        Object::Converter(converter) => {
            let ready = converter.ready()?;
            Ok(Facts { format: ready.conversion.to(), ..facts(objects, ready.source)? })
        }
        Object::Clipper(clipper) => {
            let clipper = clipper.as_ref().ok_or(Refusal::NotInitialized)?;
            Ok(Facts { size: clipper.rect.size, ..facts(objects, clipper.source)? })
        }
        Object::Turner(turner) => {
            let turner = turner.ready()?;
            let under = facts(objects, turner.source)?;
            let [x0, x1, y0, y1] = under.resolution;
            let resolution = if turner.turn.swaps() { [y0, y1, x0, x1] } else { under.resolution };
            Ok(Facts { size: turner.turn.size(under.size), resolution, ..under })
        }
        Object::Scaler(scaling) => {
            let scaling = scaling.ready()?;
            Ok(Facts { size: scaling.scaler.size(), format: scaling.scaler.format(), ..facts(objects, scaling.source)? })
        }
        Object::Decoder(_) => Ok(facts_of(shot(objects, at)?)),
        Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Err(Unread::Foreign),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::ColorContext(_) | Object::Encoder(_) | Object::EncodeFrame(_) | Object::Options(_) => Err(Unread::Stranger),
    }
}

/// 番地 `at` がゲームの流れのデコーダーの絵なら、その形式。画素を流れから読む形式に限る。
///
/// # 契約
/// - 後: ゲームの流れの PNG・BMP・JPEG の絵なら形式 @test(sake::guests wicincoming::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::tests::only_frames_are_pictures)
#[must_use]
pub fn streamed(objects: &Objects, at: u32) -> Option<Container> {
    let (decoding, _) = framed(objects, at).ok()?;
    let container = decoding.file.container;
    (matches!(decoding.tap, Tap::Guest(_)) && matches!(container, Container::Png | Container::Bmp | Container::Jpeg)).then_some(container)
}

/// 番地 `at` の源の画素が、ゲストの呼び出しを経て読めるか。
///
/// # 契約
/// - 後: ゲストの作った物か、ゲームの流れの絵に着けば真 @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::tests::wrappers_answer_from_their_sources)
#[must_use]
pub fn reads_guest(objects: &Objects, at: u32) -> bool {
    let mut at = at;
    loop {
        match objects.kind_ref(at) {
            Some(Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_)) => return true,
            Some(Object::Bitmap(bitmap)) => return bitmap.guest().is_some(),
            Some(Object::Converter(Converter::Ready(ready))) => {
                if objects.kind_ref(ready.source).is_none() {
                    return true;
                }
                at = ready.source;
            }
            Some(Object::Decoder(_)) => return streamed(objects, at).is_some(),
            // ゲームの流れの JPEG の絵の上の大きさの変換と向きの変換は、写すたびに流れを読む。
            Some(Object::Scaler(State::Ready(scaling))) => return streamed(objects, scaling.source).is_some(),
            Some(Object::Turner(Turning::Ready(turner))) => return streamed(objects, turner.source).is_some(),
            Some(Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Converter(Converter::New | Converter::Refused(_) | Converter::Broken(_) | Converter::RefusedOutside(_) | Converter::BrokenOutside(_) | Converter::BrokenInked(_)) | Object::Clipper(_) | Object::Turner(Turning::New | Turning::Refused(_)) | Object::Scaler(State::New | State::Refused(_)) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::ColorContext(_) | Object::Encoder(_) | Object::EncodeFrame(_) | Object::Options(_)) | None => return false,
        }
    }
}

/// 番地 `at` が据え付けられるビットマップか。
///
/// # 契約
/// - 後: ビットマップなら真 @test(sake_windowscodecs_core::source::tests::wrappers_answer_from_their_sources)
#[must_use]
pub fn locks(objects: &Objects, at: u32) -> bool {
    matches!(objects.kind_ref(at), Some(Object::Bitmap(_) | Object::GuestBitmap(_)))
}
