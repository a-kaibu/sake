//! 資源のビットマップを読む (user32 の `LoadBitmapA`)。
//!
//! Windows 実機 (英語版 Windows の guest/loadbitmap.golden、資源は guest/loadbitmap.rc) で測った規則:
//! - RT_BITMAP の番号か名前 (大文字と小文字を区別しない) で引き、在れば中身の詰めた DIB を画面と同じ 32 ビットの装置の
//!   ビットマップにして返す (画素の読み方は [`sake_gdi32::packed`])。最後のエラーは変えない。
//! - 無い番号と名前は NULL と ERROR_RESOURCE_NAME_NOT_FOUND。
//! - 上から下の DIB (負の高さ) は NULL で、最後のエラーは変えない。
//!
//! 系のビットマップ (hinst が NULL) は、実機の画素を持つもの ([`system_bitmap`]) を呼ぶたびに新しく作る。

use sake_num::{Absent, OrAbsent};
use sake::win::args::Hinstance;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use crate::Encoding;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, unsupported};
use sake::win::error::WinError;
use sake_gdi32::packed::{self, Header, Pixels};
use sake_gdi32::surface::Rgb;
use sake::win::Reply;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::pe::Key;

/// 資源のビットマップの関数。
pub static APIS: [Api; 2] = [
    row!(User32, "LoadBitmapA", load_bitmap_a),
    row!(User32, "LoadBitmapW", load_bitmap_w),
];

/// RT_BITMAP。
const RT_BITMAP: u16 = 2;
/// 見出しとして読むバイト数 (BITMAPINFOHEADER と BI_BITFIELDS のマスク)。
const HEAD: u32 = 52;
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
/// - 変える: なし
///
/// 篩型で絞らない: どの番号でも答える (知らなければ `None`)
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
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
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
/// - 後: 日本語版 Windows 実機の画素 (上の 8 ビットは 0) @test(sake::wizard wizfont_matches_japanese_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn() -> Pixels)]
fn check_boxes() -> Pixels {
    let color = |&index: &u8| {
        let [blue, green, red, _] = CHECK_BOXES_COLORS.get(usize::from(index)).copied().absent_default(Absent::OutOfRange).to_le_bytes();
        Rgb { red, green, blue }
    };
    Pixels { colors: CHECK_BOXES_PIXELS.iter().map(color).collect(), spare: None }
}

/// # 契約
/// - 拒む: hinst が NULL で画素を測っていない番号か名前 (OBM_CHECKBOXES と、タイトルバーのボタンでない系のビットマップ)、実行ファイルとゲストの DLL でないハンドル、資源のディレクトリか RT_BITMAP の無いモジュール、複数の言語の資源、`packed::header_of` の測っていない形、読めない中身、色表の外の番号の画素は `Unsupported`
/// - 後: hinst が NULL の OBM_CHECKBOXES とタイトルバーのボタンは、呼ぶたびに新しいビットマップ (最後のエラーは変えない) @test(sake::wizard wizfont_matches_japanese_windows) @test(sake::guests oembmp::the_default_host_matches_windows)。モジュールの資源は、在れば 32 ビットの装置のビットマップのハンドル (最後のエラーは変えない)。上から下の DIB は NULL (最後のエラーは変えない)。無い名前は NULL と ERROR_RESOURCE_NAME_NOT_FOUND @test(sake::guests loadbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前・中身を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (Hinstance, Va)) -> Result<Reply, End>)]
fn load_bitmap(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (hinst, name): (Hinstance, Va)) -> Result<Reply, End> {
    let api = match encoding {
        Encoding::Ansi => "LoadBitmapA",
        Encoding::Wide => "LoadBitmapW",
    };
    if hinst.0 == 0 {
        let Some(SystemBitmap { size: (width, height), pixels }) = system_bitmap(name.get()) else {
            return Err(unsupported(api, User32Case::NullInstanceSystemImage));
        };
        return Ok(Reply::Return(super::needs::packed_bitmap(ctx, width, height, pixels)?));
    }
    let found = match encoding {
        Encoding::Ansi => super::rescursor::resource_key(ctx, api, (hinst, name))?,
        Encoding::Wide => super::rescursor::wide_resource_key(ctx, api, (hinst, name))?,
    };
    let (module, key) = match found {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    match ctx.core().resources_of(module) {
        Ok(Some(resources)) if resources.has_kind(&Key::Id(RT_BITMAP)) => {}
        Ok(Some(_)) => return Err(unsupported(api, User32Case::ModuleWithoutBitmaps)),
        Ok(None) => return Err(unsupported(api, User32Case::ModuleWithoutResources)),
        Err(_) => return Err(unsupported(api, User32Case::NotImageHandle)),
    }
    let Some(data) = super::rescursor::single(ctx.core(), api, module, RT_BITMAP, &key)? else {
        return ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0);
    };
    let start = module.wrapping_add(data.rva);
    let head = read_at(ctx, api, start, HEAD)?;
    let layout = match packed::header_of(&head) {
        Header::Layout(layout) => layout,
        Header::TopDown(_) => return Ok(Reply::Return(0)),
        Header::Unmeasured(case) => return Err(unsupported(api, case)),
    };
    let total = layout.bits_at.checked_add(layout.bits_len).ok_or(unsupported(api, User32Case::UnreadableBitmapResource))?;
    let bytes = read_at(ctx, api, start, total)?;
    let pixels = packed::decode(&layout, &bytes).ok_or(unsupported(api, User32Case::BitmapIndexOutsideColors))?;
    let handle = super::needs::packed_bitmap(ctx, layout.width, layout.height, pixels)?;
    Ok(Reply::Return(handle))
}

/// LoadBitmapA。
///
/// # 契約
/// - 拒む: [`load_bitmap`] の拒むもの
/// - 後: ANSI の名前のビットマップ @test(sake::guests loadbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前・中身を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va)) -> Result<Reply, End>)]
fn load_bitmap_a(ctx: &mut Ctx<'_, '_, User>, args: (Hinstance, Va)) -> Result<Reply, End> {
    load_bitmap(ctx, Encoding::Ansi, args)
}

/// LoadBitmapW。
///
/// # 契約
/// - 拒む: [`load_bitmap`] の拒むもの
/// - 後: UTF-16 の名前のビットマップ @test(sake::guests loadbitmapw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前・中身を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va)) -> Result<Reply, End>)]
fn load_bitmap_w(ctx: &mut Ctx<'_, '_, User>, args: (Hinstance, Va)) -> Result<Reply, End> {
    load_bitmap(ctx, Encoding::Wide, args)
}

/// ゲストのメモリの `at` からの `len` バイト (資源の中身とその後)。
///
/// # 契約
/// - 拒む: 読めなければ `Unsupported`
/// - 後: 読んだバイト @test(sake::guests loadbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地や長さはどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, u32) -> Result<Vec<u8>, End>)]
fn read_at(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: u32, len: u32) -> Result<Vec<u8>, End> {
    let Ok(bytes) = abi::read_vec(ctx.core().process, ctx.env(), Va::new(at), host_len(len)).or_fault()? else {
        return Err(unsupported(api, User32Case::UnreadableBitmapResource));
    };
    Ok(bytes)
}
