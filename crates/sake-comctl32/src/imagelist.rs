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
pub(crate) mod shaping;
pub(super) mod icons;
pub(super) mod making;
pub(super) mod system;
#[cfg(kani)]
mod proofs;

use core::fmt::Debug;
use sake_num::{Absent, OrAbsent};
use sake_gdi32::Hgdi;
use sake_gdi32::draw::Grain;

use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_winapi::guest::Guest;
use sake_comctl32_core::imagelist::{DeleteBitmap, Destroy, Lists, get_bk_color, get_icon_size, get_image_count, get_image_info};
use sake_comctl32_core::layout::{expanse, next_list};
pub(super) use sake_comctl32_core::imagelist::{Blend, List};
use sake_raster::geom::Size;
use sake_comctl32_core::stream::{Bits, Progress, FILE_LEN, HEAD_LEN, Head, INFO_LEN, Kind, Opening, Part, Strip, TAIL_LEN, Unread, after, chunk, opening};
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::guest::host_len;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::callback::{Arg, Callback};
use crate::Next;
use sake::win::leaf;
use crate::cases::Comctl32Case;
use crate::{Comctl32, needs};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::surface::Depth;
use sake_gdi32::packed::{self, Coding, Header};
use sake::win::geom::Span;
use sake::win::pixels::read_le;
use sake::win::state;

/// 画像の並びの関数。
pub static APIS: [Api; 6] = [
    api!(Comctl32, "ImageList_Destroy", step(lists) Destroy),
    api!(Comctl32, "ImageList_GetBkColor", narrow pure(lists) get_bk_color),
    api!(Comctl32, "ImageList_GetIconSize", pure(lists) get_icon_size),
    api!(Comctl32, "ImageList_GetImageCount", narrow pure(lists) get_image_count),
    api!(Comctl32, "ImageList_GetImageInfo", narrow pure(lists) get_image_info),
    api!(Comctl32, "ImageList_Read", image_list_read, loads Metrics),
];

/// 覚えを尋ねる関数の借りるもの。
fn lists<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Lists<'a> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    Lists { guest: Guest::new(env, process), lists: &mut dll.lists, destroyed: &mut dll.destroyed, bench: &mut dll.bench }
}

impl Carry<Comctl32> for DeleteBitmap {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        needs::delete_bitmap(ctx, self.0)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}

/// 関数の名前。
const READ: &str = "ImageList_Read";
/// 帯の目印 (`BM`)。
const BITMAP_MAGIC: u32 = 0x4D42;
/// IStream::Read の、IStream の表の中の位置 (4 番目)。
const READ_SLOT: u32 = 12;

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
