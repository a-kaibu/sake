//! `GdipLoadImageFromStream(ICM)` と `GdipCreateBitmapFromStream(ICM)`。
//!
//! 読み方と画素の持ち直し方は [`sake_gdiplus_rules::loaded`]。色の管理の版も、色の情報の無いファイルでは同じ答え。

use sake_geom::Point;
use sake_core::end::Broken;
use sake_gdiplus_rules::brush::Image;
use sake_gdiplus_rules::loaded::{self, Loaded, Refusal, Shape};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::status::Status;
use sake_geom::Size;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::image::calls::State;
use crate::image::create::owned_size;
use crate::image::sheets::Source;
use crate::objects::{Shelf, answer, give, give_nothing, refused};
use crate::paint::Placed as _;

/// 流れから絵を読む関数の頼み。流れは ole32 か shlwapi (SHCreateMemStream) のもので、画素のブロックはプロセスのヒープのもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 流れを初めから終わりまで読む。CreateStreamOnHGlobal か SHCreateMemStream の流れでなければ `None`。
    Read(u32),
    /// 流れの位置を `at` にする。
    Seek {
        /// 流れ。
        stream: u32,
        /// 初めからの位置。
        at: u32,
    },
    /// 流れへの参照を `times` 個増やす。
    Hold {
        /// 流れ。
        stream: u32,
        /// 増やす数。
        times: u32,
    },
    /// 0 で埋めたヒープのブロックを取る。取れなければ `None`。
    Block(u32),
}

/// [`Wanted`] の済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Got {
    /// 流れの中身。
    Read(Option<Vec<u8>>),
    /// 位置か参照を変えた。
    Done,
    /// 取ったブロック。
    Block(Option<u32>),
}

impl Ask for Wanted {
    type Reply = Got;
}

/// 頼みを待つ読み込み。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Loading {
    /// 流れの中身を待つ。
    Reading {
        /// 流れ。
        stream: u32,
        /// 出力先。
        out: Va,
    },
    /// 流れの位置を直すのを待ち、終わったら NULL を書いて InvalidParameter。
    Refusing {
        /// 出力先。
        out: Va,
    },
    /// 見出しの終わりへ位置を移すのを待つ。
    Seeking {
        /// 流れ。
        stream: u32,
        /// 出力先。
        out: Va,
        /// 流れの中身。
        data: Vec<u8>,
    },
    /// 画素のブロックを待つ。
    Allocating {
        /// 流れ。
        stream: u32,
        /// 出力先。
        out: Va,
        /// 流れの中身。
        data: Vec<u8>,
    },
    /// 流れへの参照が増えるのを待つ。
    Holding {
        /// 絵の画素の番号。
        sheet: u32,
        /// 出力先。
        out: Va,
    },
}

/// 持ち直した形式の画素の並び。
#[must_use]
pub const fn format_of(shape: Shape) -> PixelFormat {
    match shape {
        Shape::Index1 => PixelFormat::Index1,
        Shape::Index4 => PixelFormat::Index4,
        Shape::Index8 => PixelFormat::Index8,
        Shape::Rgb24 => PixelFormat::Rgb24,
        Shape::Rgb32 => PixelFormat::Rgb32,
        Shape::Argb32 => PixelFormat::Argb32,
    }
}

pub(super) fn unmeasured() -> Halt {
    Halt::Refused(GdiplusCase::UnmeasuredImage.into())
}

fn foreign() -> Halt {
    Halt::Refused(GdiplusCase::ForeignImageStream.into())
}

/// 画素を確保できなかった答え。
const fn out_of_memory() -> Answer {
    let mut failed = answer(Status::OutOfMemory);
    failed.error = Some(WinError::NOT_ENOUGH_MEMORY);
    failed
}

/// 読めた中身。測っていない作りは断り、読めなければ `None`。
pub(super) fn read_picture(data: &[u8]) -> Result<Option<Loaded>, Halt> {
    match loaded::load(data) {
        Ok(loaded) => Ok(Some(loaded)),
        Err(Refusal::Invalid) => Ok(None),
        Err(Refusal::Unmeasured) => Err(unmeasured()),
    }
}

/// 読んだ絵の画素のブロックを頼む。大きさが決まらなければ OutOfMemory の答え。
fn allocate(loaded: &Loaded, stream: u32, out: Va, data: Vec<u8>) -> Step<Wanted, Loading> {
    let size = Size { width: loaded.size.0, height: loaded.size.1 };
    match owned_size(format_of(loaded.shape), size) {
        Some((_, bytes)) => Step::Ask(Wanted::Block(bytes), Loading::Allocating { stream, out, data }),
        None => Step::Done(answer(Status::OutOfMemory)),
    }
}

/// `block` に読めた絵の画素を写して画素の表に加え、番号を返す。大きさが決まらなければ `None`。
pub(super) fn lay(state: &mut State<'_>, loaded: &Loaded, block: u32) -> Result<Option<u32>, Halt> {
    state.pixels.insert(block);
    let format = format_of(loaded.shape);
    let size = Size { width: loaded.size.0, height: loaded.size.1 };
    let Some((stride, _)) = owned_size(format, size) else { return Ok(None) };
    let plane = Plane { format, width: size.width, height: size.height, stride, scan0: block };
    for (y, row) in (0..plane.height).zip(&loaded.rows) {
        let kept = row.get(..plane.span(plane.width)).ok_or_else(unmeasured)?;
        state.guest.write(plane.place(Point { x: 0, y }).0, kept)?;
    }
    let palette = Palette { flags: loaded.palette.0, colors: loaded.palette.1.clone() };
    let Some(key) = state.sheets.add(plane, palette, true) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
    if let Some(sheet) = state.sheets.held.get_mut(&key) {
        sheet.resolution = loaded.resolution;
        sheet.raw = loaded.raw;
        sheet.animation.clone_from(&loaded.animation);
    }
    Ok(Some(key))
}

/// `block` に画素を写した絵を作り、流れへの参照があれば増やすのを頼む。
fn keep(mut state: State<'_>, (stream, out): (u32, Va), loaded: &Loaded, block: u32) -> Result<Step<Wanted, Loading>, Halt> {
    let Some(key) = lay(&mut state, loaded, block)? else { return Ok(Step::Done(answer(Status::OutOfMemory))) };
    if let Some(sheet) = state.sheets.held.get_mut(&key) {
        sheet.flags = loaded.flags;
        sheet.source = Some(Source { stream, holds: loaded.holds, file: None });
    }
    if loaded.holds > 0 {
        return Ok(Step::Ask(Wanted::Hold { stream, times: loaded.holds }, Loading::Holding { sheet: key, out }));
    }
    Ok(Step::Done(given(state, key, out)?))
}

/// 画素 `sheet` の絵のポインタを `out` へ渡す。
fn given(mut state: State<'_>, sheet: u32, out: Va) -> Result<Answer, Halt> {
    give(Shelf { made: state.made, table: state.images }, &mut state.guest, Image::of(sheet), out)
}

/// `GdipLoadImageFromStream(流れ, 出力先)`、`GdipLoadImageFromStreamICM`、`GdipCreateBitmapFromStream`、`GdipCreateBitmapFromStreamICM`。
///
/// # 契約
/// - 拒む: ole32 か SHCreateMemStream の流れでなければ `ForeignImageStream`、測っていない作りのファイルは `UnmeasuredImage`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、NULL があれば InvalidParameter、読めないファイルは InvalidParameter で出力先に NULL を書き、流れの位置は PNG の署名があれば終わり、他は初め。画素を確保できなければ OutOfMemory で最後のエラーは ERROR_NOT_ENOUGH_MEMORY。読めれば絵を渡して Ok @test(sake::guests gdipload::the_default_host_matches_windows)
pub struct LoadFromStream;

impl Operation for LoadFromStream {
    type Args = (Va, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Loading;

    fn start(state: State<'_>, (stream, out): Self::Args) -> Result<Step<Wanted, Loading>, Halt> {
        if let Some(status) = refused(state.running, &[stream, out]) {
            return Ok(Step::Done(answer(status)));
        }
        // 流れの位置にかかわらず、初めから読む。
        Ok(Step::Ask(Wanted::Read(stream.get()), Loading::Reading { stream: stream.get(), out }))
    }

    fn resume(mut state: State<'_>, next: Loading, reply: Got) -> Result<Step<Wanted, Loading>, Halt> {
        match (next, reply) {
            (Loading::Reading { stream, out }, Got::Read(data)) => {
                let data = data.ok_or_else(foreign)?;
                let Some(loaded) = read_picture(&data)? else {
                    if loaded::png_signature(&data) {
                        return Ok(Step::Done(give_nothing(&mut state.guest, Status::InvalidParameter, out)?));
                    }
                    return Ok(Step::Ask(Wanted::Seek { stream, at: 0 }, Loading::Refusing { out }));
                };
                if let Some(header) = loaded.header_only {
                    let at = u32::try_from(header).map_err(|_| foreign())?;
                    return Ok(Step::Ask(Wanted::Seek { stream, at }, Loading::Seeking { stream, out, data }));
                }
                Ok(allocate(&loaded, stream, out, data))
            }
            (Loading::Refusing { out }, Got::Done) => Ok(Step::Done(give_nothing(&mut state.guest, Status::InvalidParameter, out)?)),
            (Loading::Seeking { stream, out, data }, Got::Done) => {
                let loaded = read_picture(&data)?.ok_or_else(unmeasured)?;
                Ok(allocate(&loaded, stream, out, data))
            }
            (Loading::Allocating { stream, out, data }, Got::Block(block)) => {
                let Some(block) = block else { return Ok(Step::Done(out_of_memory())) };
                let loaded = read_picture(&data)?.ok_or_else(unmeasured)?;
                keep(state, (stream, out), &loaded, block)
            }
            (Loading::Holding { sheet, out }, Got::Done) => Ok(Step::Done(given(state, sheet, out)?)),
            (Loading::Reading { .. } | Loading::Refusing { .. } | Loading::Seeking { .. } | Loading::Allocating { .. } | Loading::Holding { .. }, Got::Read(_) | Got::Done | Got::Block(_)) => {
                Err(Halt::Broken(Broken::State("流れの読み込みの頼みと違う答え")))
            }
        }
    }
}

#[cfg(test)]
mod tests;
