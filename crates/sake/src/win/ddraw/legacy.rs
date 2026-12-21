//! 古い IDirectDraw (v1) — DirectDrawCreate が返す、DDSURFACEDESC の時代のインターフェイス。
//!
//! 振る舞いは IDirectDraw7 とほぼ同じで、違いは記述の小ささ (0x6c) とスロットの数。
//! v1 の記述は v2 の先頭 0x6c バイトと同じ並び (caps が 1 語で終わる) なので、
//! 読むときは後ろに 0 を足し、書くときは先頭を切り出す。

use crate::win::cases::DdrawCase;
use super::api::{DD_OK, E_INVALIDARG, device, device_mut, new_object, read_in, read_word, retain, write_out};
use super::desc::{Layout, SurfaceDesc};
use super::vtables::{IDIRECTDRAW, IDIRECTDRAW7, IDIRECTDRAWSURFACE1};
use super::{Device, Kind};

/// IDirectDraw4 の IID。
const IID_V4: [u8; 16] = super::api::guid(0x9C59_509A, 0x39BD, 0x11D1, [0x8C, 0x4A, 0x00, 0xC0, 0x4F, 0xD9, 0x30, 0xC5]);
/// IDirectDraw2 の IID。
const IID_V2: [u8; 16] = super::api::guid(0xB3A6_F3E0, 0x2B43, 0x11CF, [0xA2, 0xDE, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56]);
/// IDirectDrawSurface (v1) の IID。
const IID_SURF1: [u8; 16] = super::api::guid(0x6C14_DB81, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::api::unsupported;
use crate::win::{Reply, state};

/// v1 の DDSURFACEDESC の大きさ。
const DESC1_LEN: u32 = 0x6c;

/// IDirectDraw の IID。
const IID_V1: [u8; 16] = super::api::guid(0x6C14_DB80, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
/// IDirectDraw7 の IID。
const IID_V7: [u8; 16] = super::api::guid(0x15E6_5EC0, 0x3B9C, 0x11D2, [0xB9, 0x2F, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B]);

/// 古いインターフェイスのオブジェクトから本体の番地を引く。
///
/// # 契約
/// - 拒む: 古いインターフェイスでなければ `End`
/// - 後: 本体の番地
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, &str, u32) -> Result<u32, End>)]
fn legacy_device(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<u32, End> {
    match ctx.dll().objects.get(&this).map(|object| &object.kind) {
        Some(Kind::Legacy { device } | Kind::LegacyVersioned { device, .. }) => Ok(*device),
        Some(_) => Err(unsupported(api, DdrawCase::OtherDirectDrawKind)),
        None => Err(unsupported(api, DdrawCase::NotDirectDrawObject)),
    }
}

/// 版のある古いインターフェイス (v2・v4) から本体を引く。
///
/// # 契約
/// - 拒む: 版のある古いインターフェイスでなければ `End`
/// - 後: 本体の番地
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, &str, u32) -> Result<(u32, u8), End>)]
fn versioned_device(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<(u32, u8), End> {
    match ctx.dll().objects.get(&this).map(|object| &object.kind) {
        Some(Kind::LegacyVersioned { device, version }) => Ok((*device, *version)),
        Some(_) => Err(unsupported(api, DdrawCase::OtherDirectDrawKind)),
        None => Err(unsupported(api, DdrawCase::NotDirectDrawObject)),
    }
}

/// # 契約
/// - 拒む: 既定以外の表示装置、集約、書けない出力先なら `End`。場所が尽きれば `Limit`
/// - 後: 新しい DirectDraw 本体と古いインターフェイスを作り、古い方の番地を書いて DD_OK @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 本体かインターフェイスを作った後で書けずに止まる
/// - 順序: 本体を作ってからインターフェイスを作り、番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn direct_draw_create(ctx: &mut Ctx<'_, '_, Ddraw>, (driver, out, outer): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "DirectDrawCreate";
    if driver != 0 {
        return Err(unsupported(API, DdrawCase::OtherDisplayDevice));
    }
    if outer != 0 {
        return Err(unsupported(API, DdrawCase::Aggregation));
    }
    let device = new_object(ctx, &IDIRECTDRAW7, Kind::Device(Device::default()))?;
    let legacy = new_object(ctx, &IDIRECTDRAW, Kind::Legacy { device })?;
    device_mut(ctx.dll_mut(), API, device)?.legacy = Some(legacy);
    // 実機: v7 のインターフェイスは QueryInterface で初めて外に出て、そのときの参照は 1。
    // 解放すると 0 に戻る (ddlegacy.golden の qi-v7-rel) — 本体の参照は内部のものとして数えない。
    if let Some(object) = ctx.dll_mut().objects.get_mut(&device) {
        object.refs = 0;
    }
    write_out(ctx, API, out, &legacy.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 古いインターフェイスでない、読めない IID か書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG。IDirectDraw なら参照を増やして自らを、
///   IDirectDraw7 なら本体を返して DD_OK @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_interface_legacy(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw::QueryInterface";
    let device = legacy_device(ctx, API, this)?;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = read_in(ctx, API, iid, 16)?;
    if wanted == IID_V1 {
        retain(ctx, API, this)?;
        write_out(ctx, API, out, &this.to_le_bytes())?;
        return Ok(Reply::Return(DD_OK));
    }
    if wanted == IID_V7 {
        // 実機: v1 のオブジェクトに v7 を問い合わせると通る (ddlegacy.golden の qi-v7)。
        retain(ctx, API, device)?;
        write_out(ctx, API, out, &device.to_le_bytes())?;
        return Ok(Reply::Return(DD_OK));
    }
    Err(unsupported(API, DdrawCase::DirectDrawOtherInterface))
}

/// 本体のスロットに委ねる — 古いインターフェイスから本体を引いて、v7 の実装を本体で呼ぶ。
macro_rules! delegate {
    (@word $rest:ident) => { u32 };
    ($name:ident, $inner:path, $api:literal, ($this:ident $(, $rest:ident)*)) => {
        /// v7 の実装に委ねる古いスロット。
        pub(super) fn $name(ctx: &mut Ctx<'_, '_, Ddraw>, ($this, $($rest,)*): (u32, $(delegate!(@word $rest),)*)) -> Result<Reply, End> {
            let device = legacy_device(ctx, $api, $this)?;
            $inner(ctx, (device, $($rest,)*))
        }
    };
}

delegate!(compact_legacy, super::query::compact, "IDirectDraw::Compact", (this));
delegate!(duplicate_surface_legacy, super::query::duplicate_surface, "IDirectDraw::DuplicateSurface", (this, a1, a2));
delegate!(flip_to_gdi_surface_legacy, super::query::flip_to_gdi_surface, "IDirectDraw::FlipToGDISurface", (this));
delegate!(get_caps_legacy, super::query::get_caps, "IDirectDraw::GetCaps", (this, a1, a2));
delegate!(get_four_cc_codes_legacy, super::query::get_four_cc_codes, "IDirectDraw::GetFourCCCodes", (this, a1, a2));
delegate!(get_gdi_surface_legacy, super::query::get_gdi_surface, "IDirectDraw::GetGDISurface", (this, a1));
delegate!(get_monitor_frequency_legacy, super::query::get_monitor_frequency, "IDirectDraw::GetMonitorFrequency", (this, a1));
delegate!(get_scan_line_legacy, super::query::get_scan_line, "IDirectDraw::GetScanLine", (this, a1));
delegate!(get_vertical_blank_status_legacy, super::query::get_vertical_blank_status, "IDirectDraw::GetVerticalBlankStatus", (this, a1));
delegate!(initialize_legacy, super::query::initialize_dd, "IDirectDraw::Initialize", (this, a1));
delegate!(restore_display_mode_legacy, super::query::restore_display_mode, "IDirectDraw::RestoreDisplayMode", (this));
delegate!(set_cooperative_level_legacy, super::api::set_cooperative_level, "IDirectDraw::SetCooperativeLevel", (this, a1, a2));
delegate!(wait_for_vertical_blank_legacy, super::surface::wait_for_vertical_blank, "IDirectDraw::WaitForVerticalBlank", (this, a1, a2));
delegate!(create_clipper_legacy, super::api::create_clipper, "IDirectDraw::CreateClipper", (this, a1, a2, a3));
delegate!(get_display_mode4, super::query::get_display_mode, "IDirectDraw4::GetDisplayMode", (this, a1));
delegate!(set_display_mode4, super::query::set_display_mode, "IDirectDraw4::SetDisplayMode", (this, a1, a2, a3, a4, a5));
delegate!(create_palette_legacy, super::api::create_palette, "IDirectDraw::CreatePalette", (this, a1, a2, a3, a4));
delegate!(enum_surfaces_legacy, super::query::enum_surfaces, "IDirectDraw::EnumSurfaces", (this, a1, a2, a3, a4));
delegate!(enum_display_modes_legacy, super::query::enum_display_modes, "IDirectDraw::EnumDisplayModes", (this, a1, a2, a3, a4));

/// # 契約
/// - 拒む: 古いインターフェイスでなければ `End`
/// - 後: 幅・高さ・深さの3引数で v7 の規則 (refresh・flags は 0) @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない @test(sake::guests ddlegacy::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_display_mode_legacy(ctx: &mut Ctx<'_, '_, Ddraw>, (this, width, height, bpp): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw::SetDisplayMode";
    let device = legacy_device(ctx, API, this)?;
    super::query::set_display_mode(ctx, (device, width, height, bpp, 0, 0))
}

/// # 契約
/// - 拒む: 古いインターフェイスでない、書けない出力先なら `End`
/// - 後: 表示モードを小さい記述 (0x6c) に書いて DD_OK @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_display_mode_legacy(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw::GetDisplayMode";
    let device_addr = legacy_device(ctx, API, this)?;
    // v7 の実装で v2 の記述をゲストではない場所に作るのは複雑なので、ここで直接組み立てる。
    // 並びは v2 と同じで caps の手前まで — 0x48 に形式、縦横は同じ位置。
    let (width, height, bpp) = device(ctx.dll(), API, device_addr)?.mode;
    let len = usize::try_from(DESC1_LEN).map_err(|_| state("記述の大きさ"))?;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&DESC1_LEN.to_le_bytes());
    bytes.extend_from_slice(&0x4100eu32.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&width.to_le_bytes());
    // DDPIXELFORMAT (0x48 から): size 0x20、flags 0x40 (RGB)、bpp。
    bytes.resize(0x48, 0);
    bytes.extend_from_slice(&0x20u32.to_le_bytes());
    bytes.extend_from_slice(&0x40u32.to_le_bytes());
    bytes.resize(0x58, 0);
    bytes.extend_from_slice(&bpp.to_le_bytes());
    // RGB マスク — 32 ビットの実機の答え (ddcaps.golden と同じ並び)。
    bytes.extend_from_slice(&0x00ff_0000u32.to_le_bytes());
    bytes.extend_from_slice(&0x0000_ff00u32.to_le_bytes());
    bytes.extend_from_slice(&0x0000_00ffu32.to_le_bytes());
    bytes.resize(len, 0);
    write_out(ctx, API, out, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 古いインターフェイスでない、集約、読めない記述か書けない出力先なら `End`。場所が尽きれば `Limit`
/// - 後: 記述の大きさが 0x6c でなければ E_INVALIDARG。v1 の記述を v2 に広げて読み、
///   v7 と同じ規則で面を作る — 面は古い vtable を持つ @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を読むために借りるか、メモリを確保した後や面を作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_surface_legacy(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc, out, outer): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw::CreateSurface";
    let device_addr = legacy_device(ctx, API, this)?;
    if outer != 0 {
        return Err(unsupported(API, DdrawCase::Aggregation));
    }
    // 実機: 大きさが 0x6c でなければ E_INVALIDARG (ddlegacy.golden の surf-bigsize)。
    if read_word(ctx, API, desc)? != DESC1_LEN {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let small = read_in(ctx, API, desc, DESC1_LEN)?;
    // v2 の並びに広げる — caps の 1 語はそのままの位置にあり、caps2・caps3・caps4・texture_stage は 0。
    let mut wide = small;
    wide.resize(usize::try_from(super::desc::SurfaceDesc::LEN).map_err(|_| state("記述の大きさ"))?, 0);
    let parsed = SurfaceDesc::read(&wide)?;
    super::api::create_surface_inner(ctx, API, device_addr, &parsed, out, &IDIRECTDRAWSURFACE1)
}

/// v1 の面かどうか — オブジェクトの kind を確かめるだけで、面の中身は同じ。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面の参照
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<&super::Surface, End>)]
fn surface1<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a super::Surface, End> {
    super::api::surface(ddraw, api, this)
}

/// # 契約
/// - 拒む: 面でない、読めない IID か書けない出力先なら `End`
/// - 後: 出力先が NULL か IDirectDrawSurface7 の IID なら E_INVALIDARG (実機の癖) @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_interface_surface1(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface::QueryInterface";
    surface1(ctx.dll(), API, this)?;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = read_in(ctx, API, iid, 16)?;
    // 実機: v1 の面に v7 の面の IID や知らない IID を問い合わせると E_NOINTERFACE でなく
    // E_INVALIDARG (ddlegacy.golden の surf-qi-v7)。v1 自身なら参照を増やして返す。
    if wanted == IID_SURF1 {
        retain(ctx, API, this)?;
        write_out(ctx, API, out, &this.to_le_bytes())?;
        return Ok(Reply::Return(DD_OK));
    }
    Ok(Reply::Return(E_INVALIDARG))
}

/// # 契約
/// - 拒む: 面でない、書けない出力先なら `End`
/// - 後: 面の記述を小さい形 (0x6c) で書いて DD_OK @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_surface_desc1(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface::GetSurfaceDesc";
    let current = surface1(ctx.dll(), API, this)?;
    // v2 の記述を作って先頭 0x6c を切り出す — caps の 1 語までが同じ並び。
    let wide = super::surface::describe(current, 0);
    write_desc1(ctx, API, out, &wide)
}

/// v2 以降の面の記述 `wide` の先頭 0x6c (v1 の小さい形) を `out` に書いて DD_OK を返す。
///
/// # 契約
/// - 拒む: 記述が 0x6c より短い (内部の不変条件の違反)、書けない出力先なら `End`
/// - 後: `out` に小さい形の記述を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリに書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, &[u8]) -> Result<Reply, End>)]
fn write_desc1(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, out: u32, wide: &[u8]) -> Result<Reply, End> {
    let len = usize::try_from(DESC1_LEN).map_err(|_| state("記述の大きさ"))?;
    let small = wide.get(..len).ok_or(state("記述の大きさ"))?;
    write_out(ctx, api, out, small)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機の検証の規則は v7 と同じ。記述は小さい形 (0x6c) で返す @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn lock1(ctx: &mut Ctx<'_, '_, Ddraw>, (this, rect, desc, flags, event): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface::Lock";
    surface1(ctx.dll(), API, this)?;
    // 実機: v1 の Lock は小さい記述を要求する。検証と書き込みは v7 の実装を真似るが、
    // 大きさの検査だけ 0x6c に変える — v7 の lock に大きさで分けてもらう筋は無いのでここで捌く。
    if read_word(ctx, API, desc)? != DESC1_LEN {
        return Err(unsupported(API, DdrawCase::SurfaceDescWrongSize));
    }
    match super::surface::lock_core(ctx, API, this, rect, flags, event)? {
        super::surface::LockResult::Error(hr) => Ok(Reply::Return(hr)),
        super::surface::LockResult::Locked(bytes) => write_desc1(ctx, API, desc, &bytes),
    }
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 塗りつぶしでないのに転送元が NULL なら E_INVALIDARG (ddlegacy.golden の surf-blt-null)。
///   他は v7 と同じ @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn blt1(ctx: &mut Ctx<'_, '_, Ddraw>, (this, dest, source, from, flags, fx): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface::Blt";
    surface1(ctx.dll(), API, this)?;
    // 実機: 転送元が NULL で塗りつぶしでもなければ E_INVALIDARG。
    const DDBLT_COLORFILL: u32 = 0x400;
    if source == 0 && flags & DDBLT_COLORFILL == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    super::surface::blt(ctx, (this, dest, source, from, flags, fx))
}

/// # 契約
/// - 拒む: 版のある古いインターフェイスでない、読めない IID か書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG。自分の版なら参照を増やして自らを、IDirectDraw7 なら本体を、
///   他の版なら新しいインターフェイスを作り、未知なら E_NOINTERFACE @test(sake::guests ddver::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_interface_versioned(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw4::QueryInterface";
    let (device, version) = versioned_device(ctx, API, this)?;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = read_in(ctx, API, iid, 16)?;
    const E_NOINTERFACE: u32 = 0x8000_4002;
    // 実機: 版をまたぐ問い合わせは全て通る (ddver.golden — dd4-qi-dd7/dd2/dd4・dd2-qi-dd7)。
    let addr = if wanted == IID_V7 {
        retain(ctx, API, device)?;
        device
    } else if wanted == IID_V4 {
        // 実機: 同じ版なら同じポインタを参照を増やして返す (ddver.golden の dd4-same)。
        if version == 4 {
            retain(ctx, API, this)?;
            this
        } else {
            new_object(ctx, &super::vtables::IDIRECTDRAW4, Kind::LegacyVersioned { device, version: 4 })?
        }
    } else if wanted == IID_V2 {
        if version == 2 {
            retain(ctx, API, this)?;
            this
        } else {
            new_object(ctx, &super::vtables::IDIRECTDRAW2, Kind::LegacyVersioned { device, version: 2 })?
        }
    } else if wanted == IID_V1 {
        // v1 は本体に一つだけ — 既にあれば二度目は測っていない。
        if super::api::device(ctx.dll(), API, device)?.legacy.is_some() {
            return Err(unsupported(API, DdrawCase::OldDirectDrawQueriedTwice));
        }
        let addr = new_object(ctx, &super::vtables::IDIRECTDRAW, Kind::Legacy { device })?;
        device_mut(ctx.dll_mut(), API, device)?.legacy = Some(addr);
        addr
    } else {
        return Ok(Reply::Return(E_NOINTERFACE));
    };
    write_out(ctx, API, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 版のある古いインターフェイスでない、集約、読めない記述か書けない出力先なら `End`。場所が尽きれば `Limit`
/// - 後: v4 は記述の大きさが 0x7c でなければ E_INVALIDARG (ddver.golden — 0x6c/0x68/4 は失敗)。v7 と同じ規則で面を作る
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を読むために借りるか、メモリを確保した後や面を作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_surface4(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc, out, outer): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw4::CreateSurface";
    let (device, _) = versioned_device(ctx, API, this)?;
    if outer != 0 {
        return Err(unsupported(API, DdrawCase::Aggregation));
    }
    // 実機: v4 の記述は v7 と同じ 0x7c で、他の大きさは E_INVALIDARG (ddver.golden — 0x6c/0x68/4 は失敗)。
    if read_word(ctx, API, desc)? != super::desc::SurfaceDesc::LEN {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    super::api::create_surface(ctx, (device, desc, out, outer))
}

/// # 契約
/// - 拒む: 版のある古いインターフェイスでない、集約、読めない記述か書けない出力先なら `End`。場所が尽きれば `Limit`
/// - 後: v2 は記述の大きさが 0x6c でなければ E_INVALIDARG (ddver.golden — 0x7c は失敗)。v1 と同じく小さい記述を広げて作る
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を読むために借りるか、メモリを確保した後や面を作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_surface2(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc, out, outer): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw2::CreateSurface";
    let (device, _) = versioned_device(ctx, API, this)?;
    if outer != 0 {
        return Err(unsupported(API, DdrawCase::Aggregation));
    }
    // 実機: v2 の記述は 0x6c (ddver.golden — 0x7c は失敗) — v1 と同じく小さい記述を広げる。
    if read_word(ctx, API, desc)? != DESC1_LEN {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let small = read_in(ctx, API, desc, DESC1_LEN)?;
    let mut wide = small;
    wide.resize(usize::try_from(super::desc::SurfaceDesc::LEN).map_err(|_| state("記述の大きさ"))?, 0);
    let parsed = SurfaceDesc::read(&wide)?;
    // 実機: v2 経由で作った面は v7 型 — Lock が 0x6c・0x7c の両方を通す (ddver.golden)。
    super::api::create_surface_inner(ctx, API, device, &parsed, out, &super::vtables::IDIRECTDRAWSURFACE7)
}
