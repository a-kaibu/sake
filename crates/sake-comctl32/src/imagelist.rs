//! 画像の並び (ImageList)。
//!
//! 日本語版と英語版の Windows 実機 (comctl32 5.82、guest/imagelist.golden) で測った決まり:
//! - `ImageList_Read` は IStream の Read を次の大きさで順に呼ぶ: 見出し 28、色の帯の BITMAPFILEHEADER 14・
//!   BITMAPINFOHEADER 40・色表 (8 ビット以下)・画素、ILC_MASK ならマスクの帯の同じ四つ、色の形が ILC_COLORDDB なら
//!   終わりに 22。画素は 4096 バイトに入る行の数ずつ読むが、ILC_COLOR32 の色の帯は一度に読む。
//! - Read が失敗 (負の HRESULT) を返せば NULL。S_FALSE は成功と同じで、短い分は中身で決まる。見出しの目印が `IL` か版が
//!   0x0101 でなければ 28 バイトで、帯の目印が `BM` でなければその 14 バイトで、NULL。
//! - ILC_COLORDDB の色の帯は 32 ビットの装置のビットマップ、ILC_COLOR32 は DIB セクション、マスクは白黒の装置の
//!   ビットマップ。帯は横に 4 枚ずつ並ぶ。
//! - 最後のエラーは、プロセスで初めて並びを作ったときだけ 0 にする。他は変えない。

mod reading;
pub(super) use reading::Reading;
pub(crate) use reading::read_returned;
use reading::{Gather, image_list_read};
pub(super) mod drawing;
pub(super) mod icons;
pub(super) mod making;
pub(super) mod system;
#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};
use sake_comctl32_core::layout::{COLUMNS, cell, next_list};
use sake_comctl32_core::stream::{FILE_LEN, HEAD_LEN, Head, INFO_LEN, Kind, Opening, Part, Strip, TAIL_LEN, Unread, after, chunk, opening};
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::guest::host_len;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::{ImageList, Index};
use sake::win::callback::{Arg, Callback};
use crate::Next;
use sake::win::leaf;
use crate::cases::Comctl32Case;
use crate::{Comctl32, needs};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::draw::{Grain, Share};
use sake_gdi32::surface::Depth;
use sake_gdi32::packed::{self, Coding, Header};
use sake::win::geom::Span;
use sake::win::pixels::read_le;
use sake::win::state;

/// 画像の並びの関数。
pub static APIS: [Api; 6] = [
    api!(Comctl32, "ImageList_Destroy", portable image_list_destroy),
    api!(Comctl32, "ImageList_GetBkColor", image_list_get_bk_color),
    api!(Comctl32, "ImageList_GetIconSize", portable image_list_get_icon_size),
    api!(Comctl32, "ImageList_GetImageCount", image_list_get_image_count),
    api!(Comctl32, "ImageList_GetImageInfo", image_list_get_image_info),
    api!(Comctl32, "ImageList_Read", image_list_read, loads Metrics),
];

/// 関数の名前。
const READ: &str = "ImageList_Read";
/// 帯の目印 (`BM`)。
const BITMAP_MAGIC: u32 = 0x4D42;
/// IStream::Read の、IStream の表の中の位置 (4 番目)。
const READ_SLOT: u32 = 12;

/// 画像の並び。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct List {
    /// 画像の幅と高さ。
    #[save(1)]
    size: [u32; 2],
    /// 画像の数。
    #[save(2)]
    count: u32,
    /// 帯が持てる画像の数。
    #[save(3)]
    capacity: u32,
    /// 帯を伸ばすときに増やす数 (流れから読んだ並びは `None`)。
    #[save(4)]
    grow: Option<u32>,
    /// 色の帯の画素の形。
    #[save(5)]
    grain: Grain,
    /// 背景の色。
    #[save(6)]
    background: u32,
    /// 色の帯。
    #[save(7)]
    image: Hgdi,
    /// マスクの帯。
    #[save(8)]
    mask: Option<Hgdi>,
    /// まだ画像を足していない DIB セクションの並びか (初めて足すと最後のエラーが変わる)。
    #[save(9)]
    untouched: bool,
    /// 色表を混ぜた色 (16 色と 256 色の帯。`None` は一度も混ぜていない、全て黒の色表)。
    #[save(10)]
    blend: Option<Blend>,
}

/// 並びが覚える、混ぜた色表の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Blend {
    /// 混ぜた前の色 (色なしは CLR_NONE)。
    #[save(1)]
    fore: u32,
    /// 混ぜた割合。
    #[save(2)]
    share: Share,
}

impl Gather {
    /// 帯の形。
    fn layout(&self) -> Result<packed::Layout, End> {
        match packed::header_of(&self.bytes) {
            Header::Layout(layout) => Ok(layout),
            Header::TopDown(_) | Header::Unmeasured(_) => Err(state("画像の並びの帯の見出し")),
        }
    }
}

impl Comctl32 {
    /// 並びを覚えてハンドルを返す。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 新しいハンドルの並び @test(sake::guests imagelist::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, List) -> Option<u32>)]
    fn insert_list(&mut self, list: List) -> Option<u32> {
        let handle = next_list(self.lists.last_key_value().map(|(last, _)| *last))?;
        self.lists.insert(handle, list);
        Some(handle)
    }
}

/// ハンドル `handle` の並び。NULL なら `None`。
///
/// # 契約
/// - 拒む: NULL でも並びでもないハンドル (Windows で測っていない) は `UnknownList`
/// - 後: NULL なら `None`、他は並び @test(sake::guests imagelist::the_default_host_matches_windows)
fn list_of(ctx: &Ctx<'_, '_, Comctl32>, api: &'static str, handle: u32) -> Result<Option<List>, End> {
    if handle == 0 {
        return Ok(None);
    }
    ctx.dll().lists.get(&handle).cloned().map(Some).ok_or(unsupported(api, Comctl32Case::UnknownList))
}

/// 画像の並び `handle` の画像の幅と高さ。
///
/// # 契約
/// - 拒む: 並びでないハンドルは `None`
/// - 後: 画像の大きさ @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn image_size(comctl32: &Comctl32, handle: u32) -> Option<sake_geom::Size<i32>> {
    let [width, height] = comctl32.lists.get(&handle)?.size;
    Some(sake_geom::Size { width: i32::try_from(width).ok()?, height: i32::try_from(height).ok()? })
}

/// `ImageList_Destroy(並び)`。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの、帯のビットマップを消せなければ `End`
/// - 後: NULL なら FALSE。他は並びと帯のビットマップを消して TRUE。最後のエラーは変えない @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを外した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList,)) -> Result<Reply, End>)]
fn image_list_destroy(ctx: &mut Ctx<'_, '_, Comctl32>, (handle,): (ImageList,)) -> Result<Reply, End> {
    let Some(list) = list_of(ctx, "ImageList_Destroy", handle.0)? else { return Ok(Reply::Return(FALSE)) };
    ctx.dll_mut().lists.remove(&handle.0);
    ctx.dll_mut().destroyed.insert(handle.0);
    if ctx.dll().lists.is_empty() {
        ctx.dll_mut().bench = (0, 0);
    }
    for bitmap in [Some(list.image), list.mask].into_iter().flatten() {
        needs::delete_bitmap(ctx, bitmap)?;
    }
    Ok(Reply::Return(TRUE))
}

/// `ImageList_GetBkColor(並び)`。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの
/// - 後: 背景の色 (NULL なら 0)。最後のエラーは変えない @test(sake::guests imagelist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList,)) -> Result<Reply, End>)]
fn image_list_get_bk_color(ctx: &mut Ctx<'_, '_, Comctl32>, (handle,): (ImageList,)) -> Result<Reply, End> {
    Ok(Reply::Return(list_of(ctx, "ImageList_GetBkColor", handle.0)?.map(|list| list.background).absent(Absent::Omitted, 0)))
}

/// `ImageList_GetImageCount(並び)`。
///
/// # 契約
/// - 拒む: 壊した並びを除く、[`list_of`] の拒むもの
/// - 後: 画像の数 (NULL と壊した並びなら 0)。最後のエラーは変えない @test(sake::guests imagelist::the_default_host_matches_windows) @test(sake::guests listimages::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList,)) -> Result<Reply, End>)]
fn image_list_get_image_count(ctx: &mut Ctx<'_, '_, Comctl32>, (handle,): (ImageList,)) -> Result<Reply, End> {
    if ctx.dll().destroyed.contains(&handle.0) && !ctx.dll().lists.contains_key(&handle.0) {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(list_of(ctx, "ImageList_GetImageCount", handle.0)?.map(|list| list.count).absent(Absent::Omitted, 0)))
}

/// `ImageList_GetIconSize(並び, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの、並びがあって出力先のどちらかが NULL (Windows で測っていない) なら `End`
/// - 後: NULL の並びなら何も書かずに FALSE。他は画像の幅と高さを書いて TRUE。最後のエラーは変えない。書けなければ access violation の答え @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 幅を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Va, Va)) -> Result<Reply, End>)]
fn image_list_get_icon_size(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, width, height): (ImageList, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ImageList_GetIconSize";
    let Some(list) = list_of(ctx, API, handle.0)? else { return Ok(Reply::Return(FALSE)) };
    if width.get() == 0 || height.get() == 0 {
        return Err(unsupported(API, Comctl32Case::NullSizeOut));
    }
    for (at, value) in [width, height].into_iter().zip(list.size) {
        if let Err(reply) = ctx.write_or_raise(at, &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// `ImageList_GetImageInfo(並び, 番号, IMAGEINFO)`。
///
/// # 契約
/// - 拒む: NULL の並び (Windows で測っていない) と [`list_of`] の拒むもの
/// - 後: 番号が画像の数の外なら何も書かずに FALSE。他は帯の二つのハンドル (マスクが無ければ NULL) と [`cell`] の枠を書いて TRUE (使わない二つの欄は書かない)。最後のエラーは変えない。書けなければ access violation の答え @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ハンドルを書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Index, Va)) -> Result<Reply, End>)]
fn image_list_get_image_info(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, index, info): (ImageList, Index, Va)) -> Result<Reply, End> {
    /// IMAGEINFO の枠の位置。
    const RECT_AT: u32 = 16;
    const API: &str = "ImageList_GetImageInfo";
    let list = list_of(ctx, API, handle.0)?.ok_or(unsupported(API, Comctl32Case::UnknownList))?;
    // 負の番号は符号の無い値で数の外になる (数は 16 ビット)。
    if index.0 >= list.count {
        return Ok(Reply::Return(FALSE));
    }
    let handles = sake::guest::le_bytes(&[list.image.0, list.mask.map(|mask| mask.0).absent(Absent::Unset, 0)]);
    let rect = sake::guest::le_bytes(&cell(index.0, list.size.into()));
    for (at, bytes) in [(info, handles), (info.wrapping_add(RECT_AT), rect)] {
        if let Err(reply) = ctx.write_or_raise(at, &bytes)? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}
