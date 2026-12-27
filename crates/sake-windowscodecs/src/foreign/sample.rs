//! ゲストの作った源の色からパレットを選ぶ (IWICPalette::InitializeFromBitmap)。
//!
//! 全て Windows 実機 (guest/wicguestpal.golden) で測った。F は GetPixelFormat、T は QueryInterface(IWICBitmapSourceTransform)、
//! U は QueryInterface([`IID_CONVERTING`])、S は GetSize、R は GetResolution、P は CopyPalette。一度目の F が道を決める。
//! - 24bppBGR: F U F [P] S S F R [P] の後、一度目の S の大きさの全体を一回の CopyPixels で写す (形式は三度目の F)。
//! - 他: F T F S を聞き、二度目の F が
//!   - 24bppBGR なら F [P] F R [P] の後、全体を一回で写す (そのまま通る変換器)。
//!   - CMYK なら F S T R の後、一行ずつ写す (三度目の F は CMYK か 32bppBGRA)。
//!   - 他なら U F S [P] R の後、一行ずつ写す (三度目の F は CMYK でない)。
//! - 一行ずつの写しの行の幅は、二度目の S の幅で数える。
//! - F・S・R・P・CopyPixels の失敗はそのまま返す。成功の答え (S_FALSE) は成功と扱う。QueryInterface の失敗は無視する。

use sake_windowscodecs_core::grid::Grid;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_image::{Format, Palette, Size};
use sake_save::Save;

use super::convert;
use super::create::dropped;
use sake_windowscodecs_core::turned;
use super::{COPY_PALETTE, COPY_PIXELS, GET_PIXEL_FORMAT, GET_RESOLUTION, IID_CONVERTING, IID_TRANSFORM};
use super::{asked, failed, format_in, queried, rect_bytes, size_in, sized};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::loads::{self, inked};
use crate::objects::{Halt, Object, made, palette_at, read_many, set_palette_at};
use crate::palette::picked;
use sake_windowscodecs_core::buffer::aligned;
use sake_windowscodecs_core::refusal::Refusal;

mod steps;
mod reading;

pub use steps::{Asking, Path, Reading, Start, Step};
use reading::{copied, fits, rows, third, whole};

/// 呼んでいる方法の名前。
const API: &str = "IWICPalette::InitializeFromBitmap";

/// 源に聞き始める。
///
/// # 契約
/// - 前: 引数とパレットは確かめた後 @caller
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(crate) fn start(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start) -> Result<Reply, Halt> {
    formatted(ctx, start.source, Step::First(start))
}

/// 大きさ `size` の CMYK の源を、形式・大きさ・インターフェイスを聞き終えた所から読む。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetResolution の呼び出し @test(sake::guests wicguestcut::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn inked_from(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start, size: Size) -> Result<Reply, Halt> {
    let asking = Asking { start, path: Path::Inked, size, wide: size.width, high: size.height, format: Format::Cmyk32, palette: 0, indexed: false };
    resolved(ctx, asking)
}

/// 続き `step` を付けて呼ぶ。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn formatted(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], super::Step::Sample(step))
}

/// GetSize を聞く。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetSize の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn measured(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    sized(ctx, source, super::Step::Sample(step))
}

/// インターフェイス `iid` を尋ねる。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: QueryInterface の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn inquired(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, iid: [u8; 16], step: Step) -> Result<Reply, Halt> {
    queried(ctx, source, iid, super::Step::Sample(step))
}

/// 源に新しいパレットの物を渡して CopyPalette を呼ぶ。渡したことのある物はもう一度渡す。
///
/// # 契約
/// - 拒む: 物を作れないか、源の表を読めなければ止まる
/// - 後: CopyPalette の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
fn colored(ctx: &mut Ctx<'_, '_, Windowscodecs>, asking: Asking, step: fn(Asking) -> Step) -> Result<Reply, Halt> {
    let palette = if asking.palette == 0 { made(ctx, Object::Palette(Palette::default()))? } else { asking.palette };
    let asking = Asking { palette, ..asking };
    asked(ctx, asking.start.source, COPY_PALETTE, vec![Arg::Value(palette)], super::Step::Sample(step(asking)))
}

/// 解像度を聞く。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetResolution の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn resolved(ctx: &mut Ctx<'_, '_, Windowscodecs>, asking: Asking) -> Result<Reply, Halt> {
    let args = vec![Arg::Block(vec![0; 8]), Arg::Block(vec![0; 8])];
    asked(ctx, asking.start.source, GET_RESOLUTION, args, super::Step::Sample(Step::Resolution(asking)))
}

/// QueryInterface の成功の答えを断る。何も渡さない源には E_INVALIDARG。
///
/// # 契約
/// - 拒む: 源がほかのインターフェイスに答えれば `ForeignInterface` で止まる
/// - 後: 失敗の答えなら続ける @test(sake::guests wicguestpal::the_default_host_matches_windows)
fn declined(result: u32, contents: &[Vec<u8>]) -> Result<(), Halt> {
    if failed(result) {
        return Ok(());
    }
    match contents.get(1).map(|got| got.iter().all(|&byte| byte == 0)) {
        Some(true) => Err(Refusal::InvalidArgument.into()),
        Some(false) => Err(unsupported(API, WindowscodecsCase::ForeignInterface).into()),
        None => Err(state("QueryInterface に渡した場所").into()),
    }
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源の答えの失敗はそのまま返す。源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 写す途中で止まる。源に渡したパレットと写しのブロックは返す
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let Some(resume) = step.start().converting else { return advanced(ctx, step, result, contents) };
    match advanced(ctx, step, result, contents) {
        Ok(Reply::Return(code)) | Err(Halt::Answer(Reply::Return(code))) => convert::colors_read(ctx, resume, code),
        other => other,
    }
}

/// [`returned`] の、読みの一歩。
///
/// # 契約
/// - 前: [`returned`] のもの @caller
/// - 拒む: [`returned`] の拒むもの
/// - 後: 次の呼び出しか、読みの答え @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 写す途中で止まる。源に渡したパレットと写しのブロックは返す
fn advanced(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Asked(start, direct) => {
            declined(result, contents)?;
            formatted(ctx, start.source, Step::Second(start, direct))
        }
        Step::Converting(asking) => {
            if let Err(halt) = declined(result, contents) {
                dropped(ctx, asking.palette)?;
                return Err(halt);
            }
            formatted(ctx, asking.start.source, Step::Third(asking))
        }
        Step::Again(asking) => {
            if let Err(halt) = declined(result, contents) {
                dropped(ctx, asking.palette)?;
                return Err(halt);
            }
            resolved(ctx, asking)
        }
        Step::Copied(reading) => copied(ctx, reading, result),
        Step::First(start) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let direct = format_in(API, contents)? == Format::Bgr24;
            let iid = if direct { IID_CONVERTING } else { IID_TRANSFORM };
            inquired(ctx, start.source, iid, Step::Asked(start, direct))
        }
        Step::Second(start, direct) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let format = format_in(API, contents)?;
            let path = match format {
                _ if direct => Path::Direct,
                Format::Bgr24 => Path::Through,
                Format::Cmyk32 => Path::Inked,
                Format::Bgr32 | Format::Bgra32 | Format::Pbgra32 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Rgb24 | Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16 | Format::Bgr555 | Format::Bgr565 | Format::Rgb48 | Format::Rgba64 | Format::Alpha8 | Format::Index(_) => Path::Converted,
            };
            let asking = Asking { start, path, size: Size { width: 0, height: 0 }, wide: 0, high: 0, format, palette: 0, indexed: matches!(format, Format::Index(_)) };
            if direct && matches!(format, Format::Index(_)) {
                return colored(ctx, asking, Step::Early);
            }
            measured(ctx, start.source, Step::Size(asking))
        }
        Step::Early(asking) | Step::Size(asking) | Step::Resized(asking) | Step::Third(asking) | Step::Palette(asking) | Step::Passed(asking) | Step::Fourth(asking) | Step::Resolution(asking) => {
            if failed(result) {
                dropped(ctx, asking.palette)?;
                return Ok(Reply::Return(result));
            }
            answered(ctx, step, asking, contents).or_else(|halt| {
                dropped(ctx, asking.palette)?;
                Err(halt)
            })
        }
    }
}

/// パレットを持つ前の呼び出しを終えた後の、成功の答えの続き。
///
/// # 契約
/// - 前: `asking` は `step` の持つもの @caller
/// - 拒む: 知らない形式は `UnmeasuredFormat` で止まる。形式と大きさの拒みは [`returned`] のもの
/// - 後: 次の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, asking: Asking, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let source = asking.start.source;
    match step {
        Step::Early(_) => measured(ctx, source, Step::Size(asking)),
        Step::Size(_) => {
            let asking = Asking { size: size_in(contents)?, ..asking };
            match asking.path {
                Path::Direct => measured(ctx, source, Step::Resized(asking)),
                Path::Through | Path::Inked => formatted(ctx, source, Step::Third(asking)),
                Path::Converted => inquired(ctx, source, IID_CONVERTING, Step::Converting(asking)),
            }
        }
        Step::Resized(_) => {
            let Size { width: wide, height: high } = size_in(contents)?;
            let asking = Asking { wide, high, ..asking };
            match asking.path {
                Path::Direct => formatted(ctx, source, Step::Third(asking)),
                Path::Inked => inquired(ctx, source, IID_TRANSFORM, Step::Again(asking)),
                Path::Converted => {
                    fits(asking.format, asking.size, asking.wide)?;
                    if matches!(asking.format, Format::Index(_)) { colored(ctx, asking, Step::Palette) } else { resolved(ctx, asking) }
                }
                Path::Through => Err(state("そのまま通る道の二度目の大きさ").into()),
            }
        }
        Step::Third(_) => third(ctx, asking, format_in(API, contents)?),
        Step::Palette(_) => {
            let colors = palette_at(ctx, API, asking.palette)?;
            match asking.path {
                Path::Converted | Path::Inked => {
                    if colors.colors().is_empty() {
                        return Err(Refusal::PaletteUnavailable.into());
                    }
                    resolved(ctx, asking)
                }
                Path::Direct | Path::Through => whole(ctx, asking),
            }
        }
        Step::Passed(_) => formatted(ctx, source, Step::Fourth(asking)),
        Step::Fourth(_) => {
            let format = format_in(API, contents)?;
            fits(format, asking.size, asking.size.width)?;
            resolved(ctx, Asking { format, ..asking })
        }
        Step::Resolution(_) => {
            let Size { width, height } = asking.size;
            let inside = match asking.path {
                Path::Direct => width <= asking.wide && height <= asking.high,
                Path::Through | Path::Inked | Path::Converted => true,
            };
            if width == 0 || height == 0 || !inside {
                return Err(Refusal::InvalidArgument.into());
            }
            match asking.path {
                Path::Direct | Path::Through => {
                    if matches!(asking.format, Format::Index(_)) { colored(ctx, asking, Step::Palette) } else { whole(ctx, asking) }
                }
                Path::Inked | Path::Converted => {
                    if crate::source::locks(ctx, asking.start.source) { whole(ctx, asking) } else { rows(ctx, asking) }
                }
            }
        }
        Step::First(_) | Step::Asked(..) | Step::Second(..) | Step::Converting(_) | Step::Again(_) | Step::Copied(_) => Err(state("パレットの源の続き").into()),
    }
}
