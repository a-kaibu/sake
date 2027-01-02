//! LoadBitmapA・W。処理は [`sake_user32_core::bitmapload`]。資源の在りかと系のビットマップの画素はここで答え、
//! ビットマップは gdi32 に作る。

use sake_winapi::args::{Ansi, Wide};
use core::fmt::Debug;

use sake::end::End;
use sake::pe::Key;
use sake::win::Core;
use sake::win::api::{Api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_gdi32::packed::Pixels;
use sake_gdi32::surface::Rgb;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_user32_core::bitmapload::{BitmapAsk, BitmapReply, LoadBitmap, Loading};

use crate::User;
use crate::cases::User32Case;

/// 資源のビットマップの関数。
pub static APIS: [Api; 2] = [
    row!(User32, "LoadBitmapA", narrow step(view) LoadBitmap<Ansi>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "LoadBitmapW", narrow step(view) LoadBitmap<Wide>, crate::frame::FirstUse::UNMEASURED),
];

fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Loading<'a> {
    let process = ctx.process();
    let image_base = ctx.core().image_base;
    let (_, _, _, env) = ctx.layers();
    Loading { guest: Guest::new(env, process), image_base }
}

/// RT_BITMAP。
const RT_BITMAP: u16 = 2;
/// 系のビットマップ OBM_CHECKBOXES の番号。
const OBM_CHECKBOXES: u32 = 0x7FF7;

include!(concat!(env!("OUT_DIR"), "/checkboxes_table.rs"));
include!(concat!(env!("OUT_DIR"), "/caption_table.rs"));

/// タイトルバーのボタンの系のビットマップの番号 (OBM_CLOSE・OBM_REDUCE・OBM_ZOOM・OBM_RESTORE)。
const OBM_CLOSE: u32 = 0x7FF2;
const OBM_REDUCE: u32 = 0x7FED;
const OBM_ZOOM: u32 = 0x7FEC;
const OBM_RESTORE: u32 = 0x7FEB;

/// 系のビットマップの大きさと画素。
struct SystemBitmap {
    size: (u32, u32),
    pixels: Pixels,
}

/// 番号 `name` の系のビットマップ (画素を測っていない番号は `None`)。
///
/// # 契約
/// - 後: チェックボックスの絵は日本語版、タイトルバーのボタンは英語版の Windows 実機の画素 @test(sake::guests oembmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32) -> Option<SystemBitmap>)]
fn system_bitmap(name: u32) -> Option<SystemBitmap> {
    let (size, pixels) = match name {
        OBM_CHECKBOXES => (CHECK_BOXES_SIZE, check_boxes()),
        OBM_CLOSE => (CLOSE_SIZE, measured(&CLOSE_PIXELS)),
        OBM_REDUCE => (REDUCE_SIZE, measured(&REDUCE_PIXELS)),
        OBM_ZOOM => (ZOOM_SIZE, measured(&ZOOM_PIXELS)),
        OBM_RESTORE => (RESTORE_SIZE, measured(&RESTORE_PIXELS)),
        _ => return None,
    };
    Some(SystemBitmap { size, pixels })
}

/// 0xSSRRGGBB の表の画素 (上の 8 ビットも持つ)。
///
/// # 契約
/// - 後: 表の画素を順に色と上の 8 ビットに分けたもの @test(sake::guests oembmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[u32]) -> Pixels)]
fn measured(table: &[u32]) -> Pixels {
    let color = |value: &u32| {
        let [blue, green, red, _] = value.to_le_bytes();
        Rgb { red, green, blue }
    };
    let spare = |value: &u32| {
        let [_, _, _, high] = value.to_le_bytes();
        high
    };
    Pixels { colors: table.iter().map(color).collect(), spare: Some(table.iter().map(spare).collect()) }
}

/// 系のビットマップ OBM_CHECKBOXES (チェックボックスとラジオボタンの絵) の画素。
///
/// # 契約
/// - 後: 日本語版 Windows 実機の画素 (上の 8 ビットは 0) @test(sake::guests japan::wizfont::the_japanese_host_matches_windows)
#[flux_rs::spec(fn() -> Pixels)]
fn check_boxes() -> Pixels {
    let color = |&index: &u8| {
        let [blue, green, red, _] = CHECK_BOXES_COLORS.get(usize::from(index)).copied().absent_default(Absent::OutOfRange).to_le_bytes();
        Rgb { red, green, blue }
    };
    Pixels { colors: CHECK_BOXES_PIXELS.iter().map(color).collect(), spare: None }
}

/// RT_BITMAP の資源の在りか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitmapResource {
    /// 中身の番地。
    At(u32),
    /// 資源が無い。
    Missing,
    /// モジュールでないハンドル。
    NotModule,
}

/// モジュール `module` の RT_BITMAP の資源 `key` の在りか。gdiplus も使う。
///
/// # Errors
/// 資源のディレクトリか RT_BITMAP の無いモジュール、複数の言語の資源。
///
/// # 契約
/// - 拒む: 資源のディレクトリか RT_BITMAP の無いモジュール、複数の言語の資源は `Unsupported`
/// - 後: 中身の番地、無ければ `Missing`、モジュールでなければ `NotModule` @test(sake::guests loadbitmap::the_default_host_matches_windows) @test(sake::guests gdipres::the_default_host_matches_windows)
pub fn bitmap_resource(core: &Core, api: &'static str, module: u32, key: &Key) -> Result<BitmapResource, End> {
    match core.resources_of(module) {
        Ok(Some(resources)) if resources.has_kind(&Key::Id(RT_BITMAP)) => {}
        Ok(Some(_)) => return Err(unsupported(api, User32Case::ModuleWithoutBitmaps)),
        Ok(None) => return Err(unsupported(api, User32Case::ModuleWithoutResources)),
        Err(_) => return Ok(BitmapResource::NotModule),
    }
    let data = super::rescursor::single(core, api, module, RT_BITMAP, key)?;
    let Some(data) = data else { return Ok(BitmapResource::Missing) };
    Ok(BitmapResource::At(sake_user32_core::masks::Rva { base: module, offset: data.rva }.address()))
}

impl Carry<User> for BitmapAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<BitmapReply, N>, End> {
        let reply = match self {
            BitmapAsk::System(name) => {
                let Some(SystemBitmap { size: (width, height), pixels }) = system_bitmap(name) else {
                    return Err(unsupported(keep.api(), User32Case::NullInstanceSystemImage));
                };
                BitmapReply::Made(super::needs::packed_bitmap(ctx, width, height, pixels)?)
            }
            BitmapAsk::Find { module, key } => BitmapReply::Found(match bitmap_resource(ctx.core(), keep.api(), module, &key)? {
                BitmapResource::At(at) => Some(at),
                BitmapResource::Missing => None,
                BitmapResource::NotModule => return Err(unsupported(keep.api(), User32Case::NotImageHandle)),
            }),
            BitmapAsk::Make { width, height, pixels } => BitmapReply::Made(super::needs::packed_bitmap(ctx, width, height, pixels)?),
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<BitmapReply, End> {
        Err(state("その場で済むビットマップの読みの頼みに、済んだ知らせが届いた"))
    }
}
