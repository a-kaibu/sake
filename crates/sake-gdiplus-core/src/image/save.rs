//! `GdipSaveImageToFile`。測った出力は guest/gdipsave.golden。
//!
//! - NULL の引数は InvalidParameter (最後のエラーは変えない)。貸し出している画素は、貸し出す前の持っている中身を書く。
//! - まずファイルを CREATE_ALWAYS で作る。作れなければ Win32Error (最後のエラーは CreateFileW のもの)。
//! - BMP の他の知らない符号化器は FileNotFound、個数が 0 の引数は InvalidParameter、16bppGrayScale は GenericError で、
//!   どれも作ったファイルを空のまま残す。
//! - 書けたら Ok。
//! - BMP の符号化器を使った呼び出しの最後のエラーは、プロセスで初めてなら ERROR_ENVVAR_NOT_FOUND、他は 0。

mod jpeg;
pub mod stream;

use sake_core::end::Broken;
use sake_gdiplus_rules::loaded::RawFormat;
use sake_gdiplus_rules::pixel::bmp::{self, Heading, Row, Rows, Saving};
use sake_gdiplus_rules::pixel::jpeg::Quality;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::pixel::png;
use sake_vector::real::Real;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::status::Status;
use sake_kernel32_core::handles::FileKey;
use sake_save::Save;
use sake_winapi::args::GpImage;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::image::calls::{State, keyed, resolution_of};
use crate::image::leave::lost;
use crate::image::sole::place;
use crate::objects::{answer, refused};

/// BMP の符号化器の CLSID。
pub(super) const BMP: [u8; 16] = encoder(0);
/// PNG の符号化器の CLSID。
pub(super) const PNG: [u8; 16] = encoder(6);
/// JPEG の符号化器の CLSID。
pub(super) const JPEG: [u8; 16] = encoder(1);
/// BMP と PNG と JPEG の他の、GDI+ が持つ符号化器 (GIF・TIFF) の CLSID。
const OTHERS: [[u8; 16]; 2] = [encoder(2), encoder(5)];

/// 番号 `number` の符号化器の CLSID {557cf40x-1a04-11d3-9a73-0000f81ef32e}。
const fn encoder(number: u8) -> [u8; 16] {
    [number, 0xf4, 0x7c, 0x55, 0x04, 0x1a, 0xd3, 0x11, 0x9a, 0x73, 0, 0, 0xf8, 0x1e, 0xf3, 0x2e]
}

/// ファイルを書く関数の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveAsk {
    /// UTF-16 の名前 `name` のファイルを作り直して、書くために開く。
    Create(Va),
    /// ファイルに `bytes` を書いて閉じる。
    Write {
        /// ファイル。
        file: FileKey,
        /// 中身。
        bytes: Vec<u8>,
    },
    /// 何も書かずに閉じる。
    Discard {
        /// ファイル。
        file: FileKey,
        /// BMP の符号化器を使った。
        encoder: bool,
    },
}

/// [`SaveAsk`] の済み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    /// 作って開いた。
    Opened(FileKey),
    /// 作れなかった。最後のエラーは書いてある。
    Failed,
    /// 書いて閉じた。`first` はプロセスで初めての保存。
    Written {
        /// 初めての保存。
        first: bool,
    },
    /// 閉じた。`first` は BMP の符号化器をプロセスで初めて使った。
    Discarded {
        /// 初めての使用。
        first: bool,
    },
}

impl sake_winapi::step::Ask for SaveAsk {
    type Reply = Saved;
}

/// 作った後ですること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// 絵を BMP で書く。
    Write(u32),
    /// 絵を PNG で書く。
    WritePng(u32),
    /// 絵を画質を決めて JPEG で書く。
    WriteJpeg(u32, Quality),
    /// 何も書かずに状態 `0` を返す。
    Give(Status),
}

/// 頼みを待つ保存。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pending {
    /// ファイルを作るのを待つ。
    Creating(Then),
    /// 書くのを待つ。値は BMP でない符号化器か。
    Writing(bool),
    /// 閉じるのを待つ。
    Discarding(Status),
}

/// BMP の符号化器を使った呼び出しの、状態 `status` の答え。`first` はプロセスで初めての使用。
pub(super) const fn encoded(status: Status, first: bool) -> Answer {
    let mut told = answer(status);
    told.error = Some(if first { WinError::ENVVAR_NOT_FOUND } else { WinError::SUCCESS });
    told
}

/// 状態 `status` の答え。FileNotFound は符号化器を使わないので、最後のエラーを CreateFileW のままにする。
const fn given(status: Status, first: bool) -> Answer {
    if matches!(status, Status::FileNotFound) { answer(status) } else { encoded(status, first) }
}

/// 保存する絵 `image` の dpi と画素の並びとパレット。
fn contents(state: &State<'_>, image: u32) -> Result<([Real; 2], Plane, Palette), Halt> {
    let dpi = match resolution_of(state.images, state.sheets, image)? {
        Ok(resolution) => resolution.dots(),
        Err(_) => return Err(Halt::Broken(lost())),
    };
    let Ok((_, sheet)) = keyed(state.images, state.sheets, image)? else { return Err(Halt::Broken(lost())) };
    Ok((dpi, sheet.plane, sheet.palette.clone()))
}

/// 絵 `image` の画素を `plane` の行の順に下から並べたファイルの中身。
pub(super) fn file_of(state: &mut State<'_>, image: u32) -> Result<Vec<u8>, Halt> {
    let (dpi, plane, palette) = contents(state, image)?;
    let Saving::Written { bits, rows } = bmp::saving(plane.format, plane.width) else { return Err(Halt::Broken(lost())) };
    let unmeasured = || Halt::Refused(GdiplusCase::UnmeasuredSave.into());
    let stride = bmp::row_bytes(Row { width: plane.width, bits }).ok_or_else(unmeasured)?;
    let pixels = stride.checked_mul(plane.height).ok_or_else(unmeasured)?;
    let colors: Vec<_> = palette.colors.iter().map(|color| color.to_le_bytes()).collect();
    let heading = Heading { size: sake_geom::Size { width: plane.width, height: plane.height }, bits, format: plane.format, colors: &colors, dpi, pixels };
    let mut file = bmp::header(&heading).ok_or_else(unmeasured)?;
    for y in (0..plane.height).rev() {
        let at = place(&plane, 0, y);
        match rows {
            Rows::Kept => file.extend(state.guest.read_vec(at, usize::try_from(stride).map_err(|_| unmeasured())?)?),
            Rows::Dropped => {
                let source = state.guest.read_vec(at, plane.span(plane.width))?;
                file.extend(bmp::dropped_row(&source, plane.width).ok_or_else(unmeasured)?);
            }
        }
    }
    Ok(file)
}

/// 保存する絵の形式と幅と、指定された符号化器。
pub(super) struct Source {
    pub(super) format: PixelFormat,
    pub(super) width: u32,
    pub(super) encoder: Vec<u8>,
}

/// 絵 `image` を PNG で書けるか。画素から作った絵と、BMP から読んだ絵で、色の並びが測ったものだけ。
fn png_writes(state: &State<'_>, image: u32, params: Va) -> Result<bool, Halt> {
    let Ok((_, sheet)) = keyed(state.images, state.sheets, image)? else { return Err(Halt::Broken(lost())) };
    Ok(params.get() == 0 && sheet.loan.is_none() && matches!(sheet.raw, RawFormat::Memory | RawFormat::Bmp) && png::sample(sheet.plane.format).is_some())
}

/// 絵 `image` を PNG のファイルにした中身。
pub(super) fn png_of(state: &mut State<'_>, image: u32) -> Result<Vec<u8>, Halt> {
    let unmeasured = || Halt::Refused(GdiplusCase::UnmeasuredSave.into());
    let (dpi, plane, palette) = contents(state, image)?;
    let sample = png::sample(plane.format).ok_or_else(unmeasured)?;
    let mut rows = Vec::new();
    for y in 0..plane.height {
        let source = state.guest.read_vec(place(&plane, 0, y), plane.span(plane.width))?;
        rows.extend(png::row(plane.format, &source, plane.width).ok_or_else(unmeasured)?);
    }
    let colors = if plane.format.indexed() { palette.colors.as_slice() } else { &[] };
    png::file(&png::Heading { size: sake_geom::Size { width: plane.width, height: plane.height }, sample, dpi, colors }, &rows).ok_or_else(unmeasured)
}

/// ファイルと流れへの保存に共通の確かめ。起きていなければ GdiplusNotInitialized、NULL があれば InvalidParameter。GIF と TIFF の
/// 符号化器は `UnmeasuredSave`。
pub(super) fn source(state: &mut State<'_>, image: GpImage, place: Va, id: Va) -> Result<Result<Source, Answer>, Halt> {
    if let Some(status) = refused(state.running, &[Va::new(image.0), place, id]) {
        return Ok(Err(answer(status)));
    }
    let (format, width) = match keyed(state.images, state.sheets, image.0)? {
        Ok((_, sheet)) => (sheet.plane.format, sheet.plane.width),
        Err(status) => return Ok(Err(answer(status))),
    };
    let encoder = state.guest.read_vec(id, 16)?;
    if OTHERS.iter().any(|other| encoder == other) {
        return Err(Halt::Refused(GdiplusCase::UnmeasuredSave.into()));
    }
    Ok(Ok(Source { format, width, encoder }))
}

/// 読むだけの確かめをして、ファイルを作る頼みを出す。
fn start(state: &mut State<'_>, (image, name, id, params): (GpImage, Va, Va, Va)) -> Result<Step<SaveAsk, Pending>, Halt> {
    let Source { format, width, encoder: chosen } = match source(state, image, name, id)? {
        Ok(found) => found,
        Err(told) => return Ok(Step::Done(told)),
    };
    let count = if params.get() == 0 { None } else { Some(state.guest.words::<1>(params)?) };
    let then = if chosen == JPEG {
        match jpeg::asked(state, image.0, params)? {
            Some(quality) => Then::WriteJpeg(image.0, quality),
            None => Then::Give(Status::InvalidParameter),
        }
    } else if chosen == PNG {
        if !png_writes(state, image.0, params)? {
            return Err(Halt::Refused(GdiplusCase::UnmeasuredSave.into()));
        }
        Then::WritePng(image.0)
    } else if chosen != BMP {
        Then::Give(Status::FileNotFound)
    } else if count == Some([0]) {
        Then::Give(Status::InvalidParameter)
    } else if count.is_some() {
        return Err(Halt::Refused(GdiplusCase::UnmeasuredSave.into()));
    } else {
        match bmp::saving(format, width) {
            Saving::Written { .. } => Then::Write(image.0),
            Saving::Failed => Then::Give(Status::GenericError),
            Saving::Unmeasured => return Err(Halt::Refused(GdiplusCase::UnmeasuredSave.into())),
        }
    };
    Ok(Step::Ask(SaveAsk::Create(name), Pending::Creating(then)))
}

/// 頼みの済んだ後を進める。
fn resume(mut state: State<'_>, next: Pending, reply: Saved) -> Result<Step<SaveAsk, Pending>, Halt> {
    Ok(match (next, reply) {
        (Pending::Creating(_), Saved::Failed) => Step::Done(answer(Status::Win32Error)),
        (Pending::Creating(Then::Give(status)), Saved::Opened(file)) => Step::Ask(SaveAsk::Discard { file, encoder: status != Status::FileNotFound }, Pending::Discarding(status)),
        (Pending::Creating(Then::Write(image)), Saved::Opened(file)) => Step::Ask(SaveAsk::Write { file, bytes: file_of(&mut state, image)? }, Pending::Writing(false)),
        (Pending::Creating(Then::WritePng(image)), Saved::Opened(file)) => Step::Ask(SaveAsk::Write { file, bytes: png_of(&mut state, image)? }, Pending::Writing(true)),
        (Pending::Creating(Then::WriteJpeg(image, quality)), Saved::Opened(file)) => Step::Ask(SaveAsk::Write { file, bytes: jpeg::file_of(&mut state, image, quality)? }, Pending::Writing(true)),
        (Pending::Writing(other), Saved::Written { first }) => Step::Done(encoded(Status::Ok, first && !other)),
        (Pending::Discarding(status), Saved::Discarded { first }) => Step::Done(given(status, first)),
        (Pending::Creating(_) | Pending::Writing(_) | Pending::Discarding(_), Saved::Opened(_) | Saved::Failed | Saved::Written { .. } | Saved::Discarded { .. }) => {
            return Err(Halt::Broken(Broken::State("ファイルの保存の頼みと違う答え")));
        }
    })
}

/// `GdipSaveImageToFile(絵, 名前, 符号化器, 引数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`。GIF と TIFF の符号化器、JPEG の他の個数が 0 でない引数、測っていない色の並びは `UnmeasuredSave`。名前がディスクのファイルでなければ `SaveDevice`。読めなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、NULL があれば InvalidParameter。ファイルを作れなければ Win32Error。他はモジュールの通り @test(sake::guests gdipsave::the_default_host_matches_windows)
pub struct SaveImageFile;

impl Operation for SaveImageFile {
    type Args = (GpImage, Va, Va, Va);
    type State<'a> = State<'a>;
    type Ask = SaveAsk;
    type Next = Pending;

    fn start(mut state: State<'_>, args: Self::Args) -> Result<Step<SaveAsk, Pending>, Halt> {
        start(&mut state, args)
    }

    fn resume(state: State<'_>, next: Pending, reply: Saved) -> Result<Step<SaveAsk, Pending>, Halt> {
        resume(state, next, reply)
    }
}
