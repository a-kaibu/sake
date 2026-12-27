//! 絵のファイルの中の絵 (IWICBitmapFrameDecode)。
//!
//! 全て Windows 実機 (guest/wicframe.golden・guest/wicrooms.golden・guest/wicdecoder.golden・guest/wicpng.golden・guest/wicjpeg.golden) で測った。
//! - 画素は写すたびに読む。BMP は写す行だけ、PNG は初めと上の行へ戻るときに画素の全て、GIF と JPEG は上の行へ戻るときに初めから読み直し、
//!   流れの位置と最後のエラーに見える ([`caught_up`])。
//! - 縦に粗い部品を持つ JPEG は、行を飛ばして写すと前の行が見えることがある ([`Progress::seen`]、guest/wicskip.golden)。
//! - 読み直す所の流れの中身が、作ったときと違えば止まる。
//! - 4096 バイトを超える GIF と JPEG の途中までの写しは、どこまで読んだかを測っていないので、流れの位置を読み手だけが知る所にする。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use std::rc::Rc;

use sake_image::{Close, Container, Picture, Reading, Reads, Rect, Shrink};

use super::flow::Tap;
use super::Windowscodecs;
use super::decoder::decoders;
use sake_windowscodecs_core::decoder::calls;
use super::cases::WindowscodecsCase;
use super::decoder::{Decoding, faulted};
use super::flow;
use super::objects::{Face, Facts, Halt, Object, add_ref, given, object, object_mut, query_interface, release, settled, write};
use super::reader;
use super::hresult::code;
use sake_windowscodecs_core::refusal::Refusal;
use sake_windowscodecs_core::grid::{column, lines};
use sake_windowscodecs_core::seek::Stretch;
use super::source::{self, Rows, copy_palette, copy_pixels, get_pixel_format, get_resolution, get_size};
use sake::end::End;
use sake::guest::{Va, len32, len64};
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{ComObject, DataLength};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::ole32::flow::Spot;
use sake::win::state;

mod decoding;
mod position;
mod methods;

pub(super) use decoding::{Scanned, drawn, scanned, settle};
use decoding::{caught_up, shrunk};
pub(super) use position::{again, held};
use position::{adrift, unmoved, went_on};
use methods::{get_picture_contexts, get_picture_metadata};

/// IWICBitmapFrameDecode。並びは wincodec.h の宣言の順。
pub static IWICBITMAPFRAMEDECODE: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapFrameDecode",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", get_size)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", get_resolution)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameDecode::GetMetadataQueryReader", get_picture_metadata)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameDecode::GetColorContexts", get_picture_contexts)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameDecode::GetThumbnail", pure(decoders) calls::get_frame_thumbnail)),
    ],
};

/// GIF と JPEG を一度に読むバイト数。
const BLOCK: usize = 4096;

/// 絵のどこまでを写したか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Progress {
    /// 縮めて読んだ割合。
    shrink: Shrink,
    /// 読んでいる所。
    reading: Reading,
}

impl Progress {
    /// ここから、`reads` の絵の矩形 `rect` の行を上から順に写すとき、見える行と、写し終えた所。
    ///
    /// # 契約
    /// - 後: 見える行は、前の組の残る所の他は求めた行 @test(sake::guests wicskip::the_default_host_matches_windows)
    fn seen(self, reads: Reads, rect: Rect) -> (Vec<u32>, Progress) {
        let groups = match reads {
            Reads::Blocks { groups } => groups,
            Reads::Lines { .. } | Reads::Once | Reads::Ahead { .. } => None,
        };
        let mut reading = self.reading;
        let mut rows = Vec::new();
        for y in lines(rect) {
            let (row, next) = match groups {
                Some(groups) => groups.read(reading, y),
                None => (y, Reading::after(y)),
            };
            rows.push(row);
            reading = next;
        }
        (rows, Progress { reading, ..self })
    }
}

/// 写しの前の、読み手の居る所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    /// 初めての写し。
    First,
    /// 前の続きか、より下の行。
    On,
    /// 前に写した行へ戻るか、割合を変える。
    Back,
}

/// 前に `progress` まで写した絵の、`shrink` の割合の `first` 行目からの写し。
///
/// # 契約
/// - 後: 写し終えた行へ戻るか割合が違えば `Back`、他は `On`。初めてなら `First` @kani(wic_copies_go_on_or_back)
fn turn_of(progress: Option<Progress>, shrink: Shrink, first: u32) -> Turn {
    let Some(progress) = progress else { return Turn::First };
    if progress.shrink != shrink || first < progress.reading.next() { Turn::Back } else { Turn::On }
}

/// デコーダーの `number` 番目の絵。
///
/// # 契約
/// - 拒む: 無い番目は `None`
/// - 後: その絵 @test(sake::guests wicframe::the_default_host_matches_windows)
pub(super) fn picture(decoding: &Decoding, number: u32) -> Option<&Picture> {
    decoding.file.pictures.get(usize::try_from(number).ok()?)
}

/// `this` の絵のデコーダーと番目。
///
/// # 契約
/// - 拒む: 絵のポインタでなければ `NotWicObject` で止まる
/// - 後: デコーダーの状態と絵の番目 @test(sake::guests wicframe::the_default_host_matches_windows)
pub(super) fn framed<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<(&'c Decoding, u32), End> {
    match (ctx.dll().objects.face_at(this), object(ctx, api, this)?) {
        (Some(Face::Frame(number)), Object::Decoder(decoding)) => Ok((decoding, number)),
        _ => Err(unsupported(api, WindowscodecsCase::NotWicObject)),
    }
}

/// `this` の絵。
///
/// # 契約
/// - 拒む: 絵のポインタでなければ `NotWicObject` で止まる
/// - 後: 絵 @test(sake::guests wicframe::the_default_host_matches_windows)
pub(super) fn shot<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c Picture, End> {
    let (decoding, number) = framed(ctx, api, this)?;
    picture(decoding, number).ok_or(state("デコーダーの絵"))
}

/// 番地 `this` が JPEG の絵か。
///
/// # 契約
/// - 後: JPEG のデコーダーの絵なら真 @test(sake::guests wicframe::the_default_host_matches_windows)
pub(super) fn is_jpeg(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> bool {
    matches!(ctx.dll().objects.kind_ref(this), Some(Object::Decoder(decoding)) if decoding.file.container == Container::Jpeg)
}

/// 番地 `this` が、絵を縮めながら読む物 (IWICBitmapSourceTransform) に答える絵か。
///
/// # 契約
/// - 後: JPEG と PNG の絵なら真。縮めるのは JPEG だけで、PNG は元の大きさだけを渡す @test(sake::guests wicweave::the_default_host_matches_windows)
pub(super) fn transforms(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> bool {
    matches!(ctx.dll().objects.kind_ref(this), Some(Object::Decoder(decoding)) if matches!(decoding.file.container, Container::Jpeg | Container::Png))
}

/// 絵の大きさ・形式・解像度。
///
/// # 契約
/// - 後: 解像度は double の小さい桁の語から @test(sake::guests wicframe::the_default_host_matches_windows)
pub(super) fn facts_of(picture: &Picture) -> Facts {
    let [across, down] = picture.resolution.map(f64::to_le_bytes);
    let ([a, b, c, d, e, f, g, h], [i, j, k, l, m, n, o, p]) = (across, down);
    let resolution = [u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]), u32::from_le_bytes([i, j, k, l]), u32::from_le_bytes([m, n, o, p])];
    Facts { size: picture.size, format: picture.format, resolution }
}

/// 絵の矩形の画素を読む。流れの位置と最後のエラーは Windows の読み手と同じに変わる。
///
/// # 契約
/// - 前: `rect` は `shrink` に縮めた絵に収まる空でない矩形。縮めるのは JPEG だけ @caller
/// - 拒む: 画素の壊れたファイルは [`faulted`]。流れの中身が変わっていれば `ChangedFile`、ゲームの流れのデコーダーは `ForeignStream` で止まる
/// - 後: 詰めた行の画素 @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake::guests wicpng::the_default_host_matches_windows) @test(sake::guests wicshrink::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを読んだ後で断る
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Rect, Shrink) -> Result<Rows, Halt>)]
pub(super) fn rows(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, rect: Rect, shrink: Shrink) -> Result<Rows, Halt> {
    // ゲームの流れのデコーダーは見出ししか持たないので、画素は写さない。
    if matches!(framed(ctx, api, this)?.0.tap, Tap::Guest(_)) {
        return Err(unsupported(api, WindowscodecsCase::ForeignStream).into());
    }
    let small = if shrink == Shrink::Whole { None } else { Some(shrunk(ctx, api, this, shrink)?) };
    let whole = shot(ctx, api, this)?;
    let shown = small.as_deref().absent(Absent::Omitted, whole);
    let (reads, below) = (shown.reads, lines(rect).end == shown.size.height);
    let seen = caught_up(ctx, api, this, (rect, shrink), (reads, below))?;
    drawn(match &small {
        Some(small) => small,
        None => shot(ctx, api, this)?,
    }, rect, &seen)
}

#[cfg(kani)]
mod proofs;
