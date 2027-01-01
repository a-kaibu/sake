//! `OleLoadPicture` と IPicture の方法。

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::surface::{Depth, Layout};
use sake_geom::{Point, Size};
use sake_save::Save;
use sake_winapi::args::{ComObject, Coord, DataLength, Extent, Hdc, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::{Dib, Gallery, Picture, at, bmp, bottom_up, himetric, jpeg};

mod get;
pub use get::{get_handle, get_height, get_type, get_width};
use crate::cases::Oleaut32Case;
use crate::pixels::{PixelBytes, Row};
use crate::render::{self, placement};
use crate::safearray::S_OK;

/// IID_IPicture {7BF80980-BF32-101A-8BBB-00AA00300CAB} の 16 バイト。
const IID_IPICTURE: [u8; 16] = [0x80, 0x09, 0xF8, 0x7B, 0x32, 0xBF, 0x1A, 0x10, 0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB];

/// 絵の方法の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PictureAsk {
    /// ole32 の流れの、位置から終わりまでを読む (CreateStreamOnHGlobal の流れでなければ `None`)。
    Rest(u32),
    /// gdi32 の DIB のビットマップを作る。
    Bitmap {
        /// 大きさと行の並び。
        layout: Layout,
        /// 画素。
        pixels: Vec<u8>,
    },
    /// IPicture の仮想関数の表を持つ区画を作る。
    Make,
    /// 区画を空け、絵のビットマップを消す。
    Drop {
        /// 区画の番地。
        this: u32,
        /// ビットマップ。
        bitmap: Hgdi,
    },
    /// 絵のビットマップを DC の `origin` へそのまま写す。
    Draw {
        /// DC。
        dc: u32,
        /// 写す先の左上。
        origin: Point<i32>,
        /// ビットマップ。
        bitmap: Hgdi,
    },
}

/// [`PictureAsk`] の済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pictured {
    /// 流れの中身。
    Bytes(Option<Vec<u8>>),
    /// 作ったビットマップ。
    Bitmap(Hgdi),
    /// 作った区画。
    Made(u32),
    /// 済んだ。
    Done,
}

impl Ask for PictureAsk {
    type Reply = Pictured;
}

fn refused(case: Oleaut32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 頼みの答えが違う形だった (運び手の誤り)。
const fn mismatched() -> Halt {
    Halt::Broken(sake_core::end::Broken::State("絵の頼みと違う答えが届いた"))
}

/// `out` へ `bytes` を書く。NULL か書けなければ扱わない使い方。
fn put(guest: &mut Guest<'_>, out: Va, bytes: &[u8]) -> Result<(), Halt> {
    if out.get() == 0 {
        return Err(refused(Oleaut32Case::NullOrUnwritableOut));
    }
    refuse_fault(guest.write(out, bytes), Oleaut32Case::NullOrUnwritableOut)
}

/// データ `bytes` の絵。
fn decode(bytes: &[u8]) -> Result<Dib, Oleaut32Case> {
    if bytes.starts_with(&bmp::MAGIC) {
        return bmp::decode(bytes);
    }
    let image = jpeg::decode(bytes)?;
    let too_large = Oleaut32Case::PictureTooLarge;
    let (Ok(width), Ok(height)) = (i32::try_from(image.width), i32::try_from(image.height)) else {
        return Err(too_large);
    };
    let layout = Layout::new(Size { width, height }, Depth::Rgb24).ok_or(too_large)?;
    let row = Row { width: sake_num::host_len(image.width), pixel: PixelBytes::Three }.used().ok_or(too_large)?;
    let pixels = bottom_up(layout, row, &image.bgr).ok_or(too_large)?;
    Ok(Dib { layout, pixels })
}

/// 読み込みの途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Loading {
    /// 流れを読んでいる。
    Reading {
        /// 大きさの引数。
        size: u32,
        /// 実行の形。
        run_mode: u32,
        /// 出力先。
        out: WordOut,
    },
    /// ビットマップを作っている。
    Drawing {
        /// 画素の幅と高さ。
        pixels: (u32, u32),
        /// 出力先。
        out: WordOut,
    },
    /// 区画を作っている。
    Making {
        /// 絵。
        picture: Picture,
        /// 出力先。
        out: WordOut,
    },
}

/// `OleLoadPicture(流れ, 大きさ, 実行の形, IID, 出力先)`。
///
/// # 契約
/// - 拒む: 流れでない、IID_IPicture でない、読めない IID、BMP の lSize が 0 でも流れの大きさでもない、JPEG の lSize が 0 でないか fRunmode が TRUE、
///   JPEG か BMP として扱えない中身、NULL か書けない出力先は `Unsupported`
/// - 後: 流れの位置から終わりまでを JPEG か BMP として読み、下から上の DIB のビットマップの絵を参照 1 で作って出力先へ書き、
///   最後のエラーを 0 にして S_OK。流れの参照は変えない @test(sake::guests olepicture::the_default_host_matches_windows) @test(sake::guests olebmp::the_default_host_matches_windows) @test(sake::guests olepicpos::the_default_host_matches_windows)
pub struct OleLoadPicture;

impl Operation for OleLoadPicture {
    type Args = (Va, DataLength, ValueType, Va, WordOut);
    type State<'a> = Gallery<'a>;
    type Ask = PictureAsk;
    type Next = Loading;

    fn start(mut state: Self::State<'_>, (stream, size, run_mode, iid, out): Self::Args) -> Result<Step<PictureAsk, Loading>, Halt> {
        let guid = refuse_fault(state.guest.read::<16>(iid), Oleaut32Case::UnreadableIid)?;
        if guid != IID_IPICTURE {
            return Err(refused(Oleaut32Case::OtherPictureIid));
        }
        Ok(Step::Ask(PictureAsk::Rest(stream.get()), Loading::Reading { size: size.0, run_mode: run_mode.0, out }))
    }

    fn resume(state: Self::State<'_>, next: Loading, reply: Pictured) -> Result<Step<PictureAsk, Loading>, Halt> {
        loaded(state, next, reply)
    }
}

/// 読み込みの一手。
fn loaded(mut state: Gallery<'_>, next: Loading, reply: Pictured) -> Result<Step<PictureAsk, Loading>, Halt> {
    match (next, reply) {
        (Loading::Reading { size, run_mode, out }, Pictured::Bytes(bytes)) => {
            let bytes = bytes.ok_or(refused(Oleaut32Case::StreamNotFromHglobal))?;
            let is_bmp = bytes.starts_with(&bmp::MAGIC);
            if size != 0 && !(is_bmp && sake_num::host_len(size) == bytes.len()) {
                return Err(refused(Oleaut32Case::PartialSizeArg));
            }
            if run_mode != 0 && !is_bmp {
                return Err(refused(Oleaut32Case::RunMode));
            }
            let dib = decode(&bytes).map_err(refused)?;
            let pixels = (dib.layout.width(), dib.layout.height());
            Ok(Step::Ask(PictureAsk::Bitmap { layout: dib.layout, pixels: dib.pixels }, Loading::Drawing { pixels, out }))
        }
        (Loading::Drawing { pixels, out }, Pictured::Bitmap(bitmap)) => {
            let picture = Picture { bitmap, pixels, himetric: (himetric(pixels.0).map_err(refused)?, himetric(pixels.1).map_err(refused)?) };
            Ok(Step::Ask(PictureAsk::Make, Loading::Making { picture, out }))
        }
        (Loading::Making { picture, out }, Pictured::Made(made)) => {
            state.pictures.insert(made, picture);
            put(&mut state.guest, out.at(), &out.encoded(made))?;
            Ok(Step::Done(Answer::fail(WinError::SUCCESS, S_OK)))
        }
        (Loading::Reading { .. } | Loading::Drawing { .. } | Loading::Making { .. }, Pictured::Bytes(_) | Pictured::Bitmap(_) | Pictured::Made(_) | Pictured::Done) => Err(mismatched()),
    }
}

/// 一つの頼みが済めば答える方法の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Answering(u32);

/// `IUnknown::Release(自分)`。
///
/// # 契約
/// - 拒む: 絵でないポインタは `Unsupported`
/// - 後: 参照を一つ減らして残りの数。0 になれば区画を空けてビットマップを消す (ゲストが先に消していれば何もしない)。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows) @test(sake::guests olebmp::the_default_host_matches_windows)
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = Gallery<'a>;
    type Ask = PictureAsk;
    type Next = Answering;

    fn start(state: Self::State<'_>, (this,): Self::Args) -> Result<Step<PictureAsk, Answering>, Halt> {
        Ok(match state.pictures.release(this.0).map_err(refused)? {
            Ok(left) => Step::Done(Answer::new(left.get())),
            Err(bitmap) => Step::Ask(PictureAsk::Drop { this: this.0, bitmap }, Answering(0)),
        })
    }

    fn resume(_: Self::State<'_>, Answering(value): Answering, _: Pictured) -> Result<Step<PictureAsk, Answering>, Halt> {
        Ok(Step::Done(Answer::new(value)))
    }
}

/// Render の描き終わりを待つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Drawn {
    /// プログラムの番地の幅。
    word: Word,
}

/// `IPicture::Render(自分, DC, x, y, cx, cy, 転送元の x, y, cx, cy, メタファイルの範囲)`。
///
/// # 契約
/// - 拒む: 絵でない、NULL でない prcWBounds (メタファイルの DC)、[`placement`] の拒む形は `Unsupported`
/// - 後: 絵を DC へそのまま写して S_OK。最後のエラーは、32 ビットでは変えず、x64 では 0 にする @test(sake::guests olepicture::the_default_host_matches_windows) @test(sake::guests x64olepic::the_default_host_matches_windows)
pub struct Render;

impl Operation for Render {
    type Args = (ComObject, Hdc, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, Va);
    type State<'a> = Gallery<'a>;
    type Ask = PictureAsk;
    type Next = Drawn;

    fn start(state: Self::State<'_>, (this, dc, x, y, cx, cy, src_x, src_y, src_cx, src_cy, bounds): Self::Args) -> Result<Step<PictureAsk, Drawn>, Halt> {
        let picture = state.pictures.picture(this.0).map_err(refused)?;
        if bounds.get() != 0 {
            return Err(refused(Oleaut32Case::MetafileBounds));
        }
        let asked = render::Asked { x: x.0, y: y.0, cx: cx.0, cy: cy.0, src_x: src_x.0, src_y: src_y.0, src_cx: src_cx.0, src_cy: src_cy.0 };
        let (pixels, himetric) = picture.sizes();
        let origin = placement(pixels, himetric, asked).ok_or(refused(Oleaut32Case::RenderPartOrFlipped))?;
        Ok(Step::Ask(PictureAsk::Draw { dc: dc.0, origin: at(origin), bitmap: picture.bitmap }, Drawn { word: state.word }))
    }

    fn resume(_: Self::State<'_>, Drawn { word }: Drawn, _: Pictured) -> Result<Step<PictureAsk, Drawn>, Halt> {
        Ok(Step::Done(match word {
            Word::Narrow => Answer::new(S_OK),
            Word::Wide => Answer::fail(WinError::SUCCESS, S_OK),
        }))
    }
}
