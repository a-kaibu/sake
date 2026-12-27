//! ゲストの作った源からのビットマップ (今すぐ写す CreateBitmapFromSource と CreateBitmapFromSourceRect)。
//!
//! 全て Windows 実機 (guest/wicguestbmp.golden) で測った。
//! - 聞く順は GetPixelFormat、QueryInterface({7543696A-BC8D-46B0-5F81-8D95728972BE})、GetSize、(矩形なら) もう一度 GetSize、
//!   GetPixelFormat、GetResolution、(索引の形式なら) CopyPalette、CopyPixels。
//! - 画素の形式は二度目の GetPixelFormat の答え、大きさと矩形の切り方は一度目の GetSize の答え。
//! - 写しは、ビットマップのブロックへの一回の CopyPixels。源の参照は増やさない。

use sake_windowscodecs_core::grid::Grid;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::series::{self, Method};
use sake::win::state;
use sake_image::{Format, Palette, Rect, Size};
use sake_save::Save;

use sake_windowscodecs_core::turned;
use super::lazy::{self, Fill, Lazy};
use super::{COPY_PALETTE, COPY_PIXELS, GET_PIXEL_FORMAT, GET_RESOLUTION, IID_CONVERTING, RELEASE};
use super::{asked, failed, format_in, queried, rect_bytes, size_in, sized};
use crate::Windowscodecs;
use crate::bitmap::{self, Bitmap, Held, Pixels};
use crate::cases::WindowscodecsCase;
use crate::objects::{Halt, Object, drop_reference, hand_out, made, object_mut, palette_at, retain, write};
use sake_windowscodecs_core::buffer::aligned;
use sake_windowscodecs_core::lock::Locks;
use sake_windowscodecs_core::rect::{Wish, cut};
use sake_windowscodecs_core::refusal::Refusal;

mod copying;
mod steps;

pub(super) use copying::{dropped};
use copying::{copy, finished, resolution_in};
pub use steps::{Chosen, Copying, Part, Start, Step};

/// 呼んでいる方法の名前。
const API: &str = "IWICImagingFactory::CreateBitmapFromSource";

/// 源に聞き始める。
///
/// # 契約
/// - 前: 工場と出力先と源は確かめた後 @caller
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(crate) fn start(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, out: Va, part: Part) -> Result<Reply, Halt> {
    formatted(ctx, source, Step::Format(Start { source, out: out.get(), part }))
}

/// GetPixelFormat を聞く。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestbmp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn formatted(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], super::Step::Create(step))
}

/// 大きさ `under` の源から写す矩形。
///
/// # 契約
/// - 拒む: 源の外か空の矩形は `InvalidArgument`
/// - 後: 全体の作り方は源の全体、矩形の作り方は [`sake_windowscodecs_core::rect::cut`]。終わりが大きすぎる矩形は `None` @test(sake::guests wicguestbmp::the_default_host_matches_windows)
fn chosen(part: Part, under: Size) -> Result<Option<Rect>, Refusal> {
    let Part::Cut { x, y, width, height } = part else { return Ok(Some(under.full())) };
    match (cut(Wish { start: x, count: width }, under.width), cut(Wish { start: y, count: height }, under.height)) {
        (Err(Refusal::InvalidArgument), _) | (_, Err(Refusal::InvalidArgument)) => Err(Refusal::InvalidArgument),
        (Ok((x, width)), Ok((y, height))) => Ok(Some(Rect { x, y, size: Size { width, height } })),
        _ => Ok(None),
    }
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源の答えの失敗はそのまま返す。源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 次の呼び出しか、作る方法の答え @test(sake::guests wicguestbmp::the_default_host_matches_windows)
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Format(start) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            // 写していないビットマップは、0 の作り方では形式を聞いた後でそのまま返す。
            if matches!(start.part, Part::Whole(0)) && lazy::source_of(ctx, start.source).is_some() {
                retain(ctx, API, start.source)?;
                write(ctx, Va::new(start.out), &start.source.to_le_bytes())?;
                return Ok(Reply::Return(S_OK));
            }
            if matches!(start.part, Part::Whole(1)) {
                hand_out(ctx, Object::GuestBitmap(Lazy { source: start.source }), Va::new(start.out))?;
                return Ok(series::methods(ctx, vec![Method::add_ref(start.source)], S_OK)?);
            }
            queried(ctx, start.source, IID_CONVERTING, super::Step::Create(Step::Query(start)))
        }
        Step::Query(start) => {
            if !failed(result) {
                // 成功の答えで何も渡さない源は E_INVALIDARG。
                return match contents.get(1).map(|got| got.iter().all(|&byte| byte == 0)) {
                    Some(true) => Err(Refusal::InvalidArgument.into()),
                    Some(false) => Err(unsupported(API, WindowscodecsCase::ForeignInterface).into()),
                    None => Err(state("QueryInterface に渡した場所").into()),
                };
            }
            if matches!(start.part, Part::Whole(option) if option > 2) {
                return Err(Refusal::InvalidArgument.into());
            }
            sized(ctx, start.source, super::Step::Create(Step::Size(start)))
        }
        Step::Size(start) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let chosen = Chosen { start, rect: chosen(start.part, size_in(contents)?)? };
            match start.part {
                Part::Whole(_) | Part::Fill(_) => formatted(ctx, start.source, Step::Again(chosen)),
                Part::Cut { .. } => sized(ctx, start.source, super::Step::Create(Step::Resized(chosen))),
            }
        }
        Step::Resized(chosen) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            formatted(ctx, chosen.start.source, Step::Again(chosen))
        }
        Step::Again(chosen) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let format = format_in(API, contents)?;
            let rect = chosen.rect.ok_or(Refusal::ValueOverflow)?;
            let stride = aligned(format.row_bytes(rect.size.width))?;
            turned::bounded(format, rect.size, stride)?;
            let args = vec![Arg::Block(vec![0; 8]), Arg::Block(vec![0; 8])];
            asked(ctx, chosen.start.source, GET_RESOLUTION, args, super::Step::Create(Step::Resolution(chosen, format)))
        }
        Step::Resolution(chosen, format) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let Chosen { start, rect } = chosen;
            let rect = rect.ok_or(state("ビットマップの矩形"))?;
            if rect.size.width == 0 || rect.size.height == 0 {
                return Err(Refusal::InvalidArgument.into());
            }
            let fill = match start.part {
                Part::Fill(fill) => Some(fill),
                Part::Whole(_) | Part::Cut { .. } => None,
            };
            let copying = Copying { source: start.source, out: start.out, rect, format, resolution: resolution_in(contents)?, palette: 0, fill, view: matches!(start.part, Part::Whole(0)) };
            if !matches!(format, Format::Index(_)) {
                return copy(ctx, copying);
            }
            let palette = made(ctx, Object::Palette(Palette::default()))?;
            let step = Step::Palette(Copying { palette, ..copying });
            asked(ctx, start.source, COPY_PALETTE, vec![Arg::Value(palette)], super::Step::Create(step))
        }
        Step::Palette(copying) => {
            if failed(result) {
                dropped(ctx, copying.palette)?;
                return Ok(Reply::Return(result));
            }
            copy(ctx, copying)
        }
        Step::Pixels(copying, held) => finished(ctx, copying, held, result),
        Step::Released(fill) => lazy::used(ctx, fill),
    }
}
