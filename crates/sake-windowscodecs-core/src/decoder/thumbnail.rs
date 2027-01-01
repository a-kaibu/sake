//! IWICBitmapFrameDecode::GetThumbnail。
//!
//! 全て Windows 実機 (guest/wicframe.golden・guest/wicthumb.golden) で測った。JPEG の縮小の絵は、解像度を持つ自分の画素の
//! IWICBitmap になる。

use sake_image::{Container, Picture, Thumb, thumbnail};
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use crate::cases::WindowscodecsCase;

use crate::answering::{Stop, foreign, given};
use crate::buffer::aligned;
use crate::factory::bitmaps::{Next, State, Wanted, answered, resume};
use crate::guestly::pointed;
use crate::object::{Face, Object};
use crate::refusal::Refusal;
use crate::source::facts_of;

/// IWICBitmapFrameDecode::GetThumbnail。
pub struct GetFrameThumbnail;

/// 縮小の絵の画素を、行を 4 バイトに揃えて一つに並べる。
fn flattened(picture: &Picture) -> Result<(u32, Vec<u8>), Stop> {
    let stride = aligned(picture.format.row_bytes(picture.size.width))?;
    let width = usize::try_from(stride).map_err(|_| Refusal::ValueOverflow)?;
    let rows = picture.pixels.as_ref().map_err(|_| Refusal::NoThumbnail)?;
    let mut pixels = Vec::new();
    for y in 0..picture.size.height {
        let end = pixels.len().saturating_add(width);
        pixels.extend_from_slice(rows.row(y));
        pixels.resize(end, 0);
    }
    Ok((stride, pixels))
}

/// デコーダー `this` の JPEG の絵の縮小の絵を、ビットマップにする頼み。
fn planned(state: &mut State<'_>, this: ComObject, out: WordOut) -> Result<(Wanted, Next), (Stop, bool)> {
    let stranger = || (Stop::Halted(foreign()), false);
    let (Some(Face::Frame(_)), Some(Object::Decoder(decoding))) = (state.objects.face_at(this.0), state.objects.kind_ref(this.0)) else { return Err(stranger()) };
    if decoding.file.container == Container::Ico {
        // Windows はアイコンの絵から色を減らした絵を作る。その色の選び方は測っていない。
        return Err((Stop::Halted(Halt::Refused(WindowscodecsCase::UnmeasuredFile.into())), false));
    }
    if decoding.file.container != Container::Jpeg {
        return Err((Stop::Refused(Refusal::NoThumbnail), false));
    }
    given(out.at().get()).map_err(|refusal| (Stop::from(refusal), false))?;
    pointed(&mut state.guest, out, 0).map_err(|fault| (Stop::from(fault), false))?;
    let main = decoding.file.pictures.first().ok_or_else(stranger)?.size;
    let picture = match thumbnail(&decoding.data, main) {
        Thumb::Missing => return Err((Stop::Refused(Refusal::NoThumbnail), false)),
        // 縮小の絵の見出しまで読むと、最後のエラーは 0 になる。
        Thumb::Refused => return Err((Stop::Refused(Refusal::NoThumbnail), true)),
        Thumb::Made(picture) => picture,
    };
    let (stride, pixels) = flattened(&picture).map_err(|stop| (stop, true))?;
    let bytes = u32::try_from(pixels.len()).map_err(|_| (Stop::Refused(Refusal::ValueOverflow), true))?;
    let facts = facts_of(&picture);
    Ok((Wanted::Zeroed(bytes), Next::Filled { size: facts.size, format: facts.format, resolution: facts.resolution, stride, pixels, out }))
}

impl Operation for GetFrameThumbnail {
    type Args = (ComObject, WordOut);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 絵でなければ `NotWicObject` で、ICO の絵は `UnmeasuredFile` で止まる。書けなければ access violation
    /// - 後: JPEG でなければ出力先を見ず WINCODEC_ERR_CODECNOTHUMBNAIL。出力先の NULL は E_INVALIDARG。縮小の絵が使えなければ NULL を書いて WINCODEC_ERR_CODECNOTHUMBNAIL (見出しまで読めたら最後のエラーは 0)。他は縮小の絵を持つビットマップを作る @test(sake::guests wicthumb::the_default_host_matches_windows) @test(sake::guests wicframe::the_default_host_matches_windows)
    fn start(mut state: State<'_>, (this, out): Self::Args) -> Result<Step<Wanted, Next>, Halt> {
        match planned(&mut state, this, out) {
            Ok((wanted, next)) => Ok(Step::Ask(wanted, next)),
            Err((stop, fresh)) => answered(stop, fresh).map(Step::Done),
        }
    }

    fn resume(state: State<'_>, next: Next, reply: Option<u32>) -> Result<Step<Wanted, Next>, Halt> {
        match resume(state, next, reply)? {
            Step::Done(answer) => Ok(Step::Done(Answer::fail(WinError::SUCCESS, answer.value))),
            step @ Step::Ask(..) => Ok(step),
        }
    }
}
