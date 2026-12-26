//! DirectDraw の照会 — GetCaps・GetDisplayMode・GetFourCCCodes。どの版からも同じ関数を使い、記述の形と渡す面の版だけが違う。
//!
//! 実機の測定: GetCaps は DDCAPS の大きさが 0x13c・0x16c・0x17c のときだけ成功し、NULL や
//! 大きさ欄の合わない構造は E_INVALIDARG (ddcaps.golden)。能力の値は参照機の答えを写す。
//! GetDisplayMode は参照機の表示 (2560×1440・32bpp) を答える。GetFourCCCodes は DD_OK で個数を変えない。

use sake::guest::Va;
use sake::win::args::{ComObject, DataLength, Flags, Hdc, Millis, Number};
use crate::ddraw::cases::DdrawCase;
use super::api::{DD_OK, DDERR_NOTFOUND, E_INVALIDARG, CO_E_NOTINITIALIZED, device, device_mut, kind_mut, laid_out, not_initialized, read_word, surface, write_out};
use super::faces::{DrawVersion, SurfaceVersion};
use super::refs::{draw_version, lend, new_object, surface_face};
use super::modes::MODES;
use super::refs::core_of;
use super::{Chain, DDSCAPS_PRIMARYSURFACE, Kind};
use sake_gdi32::Lent;
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::Reply;

/// 主面は写せない。
const DDERR_CANTDUPLICATE: u32 = 0x8876_0247;

const API_CAPS: &str = "IDirectDraw7::GetCaps";

/// CAPS7_DRIVER — 参照機の答え (ddcaps.golden)。欄は DWORD の番号と値。
const CAPS_DRIVER: &[(usize, u32)] = &[
    (0, 0x0000_017c),
    (1, 0x85d0_07c1),
    (2, 0xa06a_b200),
    (3, 0x0000_0200),
    (4, 0x0001_54e0),
    (15, 0xffff_0000),
    (16, 0xff1e_0000),
    (19, 0x0000_0018),
    (31, 0x0000_1000),
    (33, 0x3046_727c),
    (43, 0x0000_0040),
    (52, 0x0000_1000),
    (54, 0x0000_0040),
    (63, 0x0000_1000),
    (79, 0x85d0_07c1),
    (80, 0xa062_b200),
    (81, 0x0000_0200),
    (82, 0x0001_54e0),
    (89, 0x0000_1000),
    (91, 0x3046_727c),
    (92, 0x0000_0200),
];

/// CAPS7_HEL — 参照機の HEL の答え (ddcaps.golden)。
const CAPS_HEL: &[(usize, u32)] = &[
    (0, 0x0000_017c),
    (1, 0xf4c0_8241),
    (2, 0x0000_0001),
    (3, 0x0000_0200),
    (4, 0x0003_fce3),
    (6, 0x0000_0347),
    (14, 0x0000_0400),
    (25, 0x0000_0001),
    (31, 0x0000_1000),
    (32, 0x8000_0000),
    (33, 0x0042_1350),
    (43, 0xf4c0_8241),
    (44, 0x0000_0200),
    (45, 0x0003_fce3),
    (46, 0x0000_0001),
    (52, 0x0000_1000),
    (53, 0x8000_0000),
    (54, 0xf4c0_8241),
    (55, 0x0000_0200),
    (56, 0x0003_fce3),
    (57, 0x0000_0001),
    (63, 0x0000_1000),
    (64, 0x8000_0000),
    (65, 0xf4c0_8241),
    (66, 0x0000_0200),
    (67, 0x0003_fce3),
    (68, 0x0000_0001),
    (74, 0x0000_1000),
    (75, 0x8000_0000),
    (79, 0xf4c0_8241),
    (80, 0x0000_0001),
    (81, 0x0000_0200),
    (82, 0x0003_fce3),
    (83, 0x0000_0001),
    (89, 0x0000_1000),
    (90, 0x8000_0000),
    (91, 0x0042_1350),
    (92, 0x0000_0200),
];

/// ひとつの構造に能力を書く。大きさに収まる欄だけ書く。
#[flux_rs::spec(fn(&mut [u8], u32, &[(usize, u32)]))]
fn fill_caps(out: &mut [u8], size: u32, table: &[(usize, u32)]) {
    let size = sake::guest::host_len(size);
    for &(index, value) in table {
        let at = index.wrapping_mul(4);
        if at.wrapping_add(4) <= size && let Some(slot) = out.get_mut(at..at.wrapping_add(4)) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の答えを構造に書いて DD_OK。大きさの合わない構造や NULL なら E_INVALIDARG @test(sake::guests ddcaps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_caps(ctx: &mut Ctx<'_, '_, Ddraw>, (this, driver, hel): (ComObject, Va, Va)) -> Result<Reply, End> {
    device(ctx.dll(), API_CAPS, this.0)?;
    if driver.get() == 0 && hel.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 大きさの欄が 0x13c・0x16c・0x17c のいずれかでなければ E_INVALIDARG。先に両方確かめてから書く。
    let mut sides = Vec::new();
    for (target, table) in [(driver.get(), CAPS_DRIVER), (hel.get(), CAPS_HEL)] {
        if target != 0 {
            let size = read_word(ctx, API_CAPS, target)?;
            if !matches!(size, 0x13c | 0x16c | 0x17c) {
                return Ok(Reply::Return(E_INVALIDARG));
            }
            sides.push((target, table, size));
        }
    }
    for (target, table, size) in sides {
        let mut out = vec![0u8; sake::guest::host_len(size)];
        fill_caps(&mut out, size, table);
        write_out(ctx, API_CAPS, target, &out)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// 表示の周波数 (GetDisplayMode の答え)。
pub(super) const NOW_RATE: u32 = 60;

/// モードの記述の形: DirectDraw 4 からの DDSURFACEDESC2 と、2 までの DDSURFACEDESC。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescForm {
    /// 0x7c バイト。
    Second,
    /// 0x6c バイト。DDSURFACEDESC2 と同じ並びで、能力の最初の語で終わる。
    First,
}

impl DescForm {
    /// 記述の大きさ。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: DDSURFACEDESC2 なら 0x7c、DDSURFACEDESC なら 0x6c @test(sake::guests ddrate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 二つの値のどちらでも (表を選ぶだけ)
    pub(super) const fn size(self) -> u32 {
        match self {
            Self::Second => 0x7c,
            Self::First => 0x6c,
        }
    }

    /// EnumDisplayModes の枠のうち、呼び返しへ渡す記述と引数と戻り先の他の分のバイト数。
    ///
    /// 呼び返しに入ったときのスタックポインタは、EnumDisplayModes に入ったときより版 1・2 で 0x280、版 4・7 で 0x1c0 だけ低い
    /// (Windows 実機 guest/ddresidue.golden)。呼び返しが書かずに読む語 (体験版 4025 の dmSize) は、この深さで決まる。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 記述の大きさと、引数二つと戻り先 (12) を足すと、測った深さになる @kani(ddraw_callback_depth) @test(sake::guests ddresidue::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 二つの値のどちらでも (表を選ぶだけ)
    pub(super) const fn frame(self) -> u32 {
        match self {
            Self::Second => 0x138,
            Self::First => 0x208,
        }
    }
}

/// モードの記述の 0 でない語の位置と値。実機の配置 (ddrate.golden)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 大きさ・旗 0x4100e・縦横・行のバイト数・周波数と、色のマスクのある画素の形式。位置は小さい順 @kani(ddraw_mode_words) @test(sake::guests ddrate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 縦横と深さはどの値でも (写すだけ)
pub(super) const fn mode_words((width, height, bpp): (u32, u32, u32), rate: u32, form: DescForm) -> [(usize, u32); 12] {
    [
        (0, form.size()),
        (4, 0x4100e),
        (8, height),
        (12, width),
        (16, width.wrapping_mul(bpp / 8)),
        (24, rate),
        (0x48, 0x20),
        (0x4c, 0x40),
        (0x54, bpp),
        (0x58, 0x00ff_0000),
        (0x5c, 0x0000_ff00),
        (0x60, 0x0000_00ff),
    ]
}

/// モード (幅・高さ・深さ) と書き換えの周波数 (0 は渡さない) の記述。
///
/// # 契約
/// - 拒む: 失敗しない (欄の位置は定数で構造に収まる)
/// - 後: [`mode_words`] を置いた、`form` の大きさの記述 @test(sake::guests ddrate::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 縦横と深さはどの値でも (写すだけ)
pub(super) fn mode_desc(mode: (u32, u32, u32), rate: u32, form: DescForm) -> Result<Vec<u8>, End> {
    let whole: [u8; 0x7c] = laid_out(&mode_words(mode, rate, form))?;
    let size = usize::try_from(form.size()).map_err(|_| sake::win::state("記述の大きさ"))?;
    Ok(whole.into_iter().take(size).collect())
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: いまの表示モードを、呼んだ版の形 ([`DescForm`]) の記述で書いて DD_OK @test(sake::guests ddcaps::the_default_host_matches_windows) @test(sake::guests ddver::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_display_mode(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetDisplayMode";
    if not_initialized(ctx.dll(), this.0) {
        return Ok(Reply::Return(CO_E_NOTINITIALIZED));
    }
    // 実機の答え (ddcaps.golden): dwFlags=0x4100e。縦横と深さは SetDisplayMode で変わる (ddmode.golden)。
    let mode = device(ctx.dll(), API, this.0)?.mode;
    let form = draw_version(ctx.dll(), API, this.0)?.surface().form();
    write_out(ctx, API, desc.get(), &mode_desc(mode, NOW_RATE, form)?)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機どおり DD_OK。個数は呼んだ側の値のまま @test(sake::guests ddcaps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_four_cc_codes(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _count, _codes): (ComObject, Va, Va)) -> Result<Reply, End> {
    device(ctx.dll(), "IDirectDraw7::GetFourCCCodes", this.0)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の答え — caps に 0x1000 (DDSCAPS_TEXTURE) があれば total 0xffff0000・free 0xff1e0000、
///   なければ total 0xc0000000・free 0xbf1f0000 を書いて DD_OK @test(sake::guests ddenum::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_available_vid_mem(ctx: &mut Ctx<'_, '_, Ddraw>, (this, caps, total, free): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetAvailableVidMem";
    device(ctx.dll(), API, this.0)?;
    let caps_word = read_word(ctx, API, caps.get())?;
    // 実機 (ddenum.golden): free は total よりちょうど 0xe10000 少ない。
    let (total_v, free_v) = if caps_word & 0x1000 != 0 { (0xffff_0000_u32, 0xff1e_0000_u32) } else { (0xc000_0000_u32, 0xbf1f_0000_u32) };
    write_out(ctx, API, total.get(), &total_v.to_le_bytes())?;
    write_out(ctx, API, free.get(), &free_v.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 走査線の番号 (0 とする) を書いて DD_OK — 実機の値は時刻で変わるので戻り値だけ測定 @test(sake::guests ddenum::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_scan_line(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetScanLine";
    device(ctx.dll(), API, this.0)?;
    write_out(ctx, API, out.get(), &0u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 垂直帰線の状態 (0 とする) を書いて DD_OK — 実機の値は時刻で変わるので戻り値だけ測定 @test(sake::guests ddenum::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_vertical_blank_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetVerticalBlankStatus";
    device(ctx.dll(), API, this.0)?;
    write_out(ctx, API, out.get(), &0u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// DEVICE_IDENTIFIER — 参照機の装置の識別 (ddquery.golden)。欄は DWORD の番号と値。
/// 文字列は先頭に固定で入る: szDriver 512 バイト・szDescription 512 バイト。
const DEVICE_IDENTIFIER: &[(usize, u32)] = &[
    (0, 0x646c_766e),
    (1, 0x2e64_6d75),
    (2, 0x006c_6c64),
    (3, 0x6574_7379),
    (4, 0x5c32_336d),
    (5, 0x7669_7244),
    (6, 0x7453_7265),
    (7, 0x5c65_726f),
    (8, 0x656c_6946),
    (9, 0x6f70_6552),
    (10, 0x6f74_6973),
    (11, 0x6e5c_7972),
    (12, 0x6964_5f76),
    (13, 0x6769_7073),
    (14, 0x666e_692e),
    (15, 0x646d_615f),
    (16, 0x635f_3436),
    (17, 0x3632_3563),
    (18, 0x3363_6363),
    (19, 0x6637_3832),
    (20, 0x5c64_6335),
    (21, 0x646c_766e),
    (22, 0x2e64_6d75),
    (23, 0x006c_6c64),
    (128, 0x4449_564e),
    (129, 0x4720_4149),
    (130, 0x726f_4665),
    (131, 0x5220_6563),
    (132, 0x3220_5854),
    (133, 0x2030_3830),
    (134, 0x0000_6954),
    (258, 0x0000_10de),
    (259, 0x0000_1e07),
    (260, 0x37c4_1458),
    (261, 0x0000_00a1),
    (262, 0xd7b7_1e3e),
    (263, 0x11cf_5d47),
    (264, 0x17c4_77e8),
    (265, 0x35cd_c20e),
    (266, 0x0000_0001),];

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の答え — 100 (0x64) Hz を書いて DD_OK @test(sake::guests ddquery::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_monitor_frequency(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetMonitorFrequency";
    device(ctx.dll(), API, this.0)?;
    write_out(ctx, API, out.get(), &0x64u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でない、書けない出力先なら `End`
/// - 後: 主面が無ければ面を書かず DDERR_NOTFOUND。あれば参照を一つ足して書いて DD_OK。渡す版は、IDirectDraw7・4 なら同じ番号の版、前の版なら主面を作った版 @test(sake::guests ddquery::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_gdi_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetGDISurface";
    let Some(primary) = device(ctx.dll(), API, this.0)?.primary else { return Ok(Reply::Return(DDERR_NOTFOUND)) };
    let version = draw_version(ctx.dll(), API, this.0)?;
    let face = if version.held() { surface_face(ctx, API, primary, version.surface())? } else { primary };
    lend(ctx, API, out.get(), face)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機 (主面の無い・排他でない状態) は 0x887600ff @test(sake::guests ddquery::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn flip_to_gdi_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    device(ctx.dll(), "IDirectDraw7::FlipToGDISurface", this.0)?;
    Ok(Reply::Return(0x8876_00ff))
}

/// GetDC の DC `hdc` を開いている面。
///
/// # 契約
/// - 拒む: どの面も `hdc` を開いていなければ `None`
/// - 後: 面の本体の番地 @test(sake::guests ddfaces::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
fn surface_of_dc(ddraw: &Ddraw, hdc: u32) -> Option<u32> {
    for (at, object) in &ddraw.objects {
        if let Kind::Surface(surface) = &object.kind
            && surface.dc.as_ref().map(Lent::handle) == Some(hdc)
        {
            return Some(*at);
        }
    }
    None
}

/// # 契約
/// - 拒む: DirectDraw 本体でない、書けない出力先なら `End`
/// - 後: NULL の出力先は E_INVALIDARG、GetDC の DC でなければ NULL を書いて DDERR_NOTFOUND。面の [`super::faces::DrawVersion::of_dc_surface`] の版に参照を一つ足して書いて DD_OK @test(sake::guests ddquery::the_default_host_matches_windows) @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Hdc, Va)) -> Result<Reply, End>)]
pub(super) fn get_surface_from_dc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, hdc, out): (ComObject, Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetSurfaceFromDC";
    let version = draw_version(ctx.dll(), API, this.0)?.of_dc_surface();
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(core) = surface_of_dc(ctx.dll(), hdc.0) else {
        write_out(ctx, API, out.get(), &[0; 4])?;
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let face = surface_face(ctx, API, core, version)?;
    lend(ctx, API, out.get(), face)?;
    Ok(Reply::Return(DD_OK))
}

/// ddraw.dll の関数 GetSurfaceFromDC: DC の面と、面の DirectDraw の表示の装置の DC。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`。オブジェクトが尽きれば `Limit`
/// - 後: `out` が NULL なら E_INVALIDARG、`device_dc` が NULL なら面へ NULL を書いて E_INVALIDARG、GetDC の DC でなければ両方へ NULL を書いて DDERR_NOTFOUND。
///   ほかは IDirectDrawSurface に参照を一つ足して書き、画面の DC を書いて DD_OK @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
/// - 順序: 画面の DC を用意してから面を渡す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (Hdc, Va, Va)) -> Result<Reply, End>)]
pub(super) fn surface_from_dc(ctx: &mut Ctx<'_, '_, Ddraw>, (hdc, out, device_dc): (Hdc, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetSurfaceFromDC";
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if device_dc.get() == 0 {
        write_out(ctx, API, out.get(), &[0; 4])?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(core) = surface_of_dc(ctx.dll(), hdc.0) else {
        write_out(ctx, API, out.get(), &[0; 4])?;
        write_out(ctx, API, device_dc.get(), &[0; 4])?;
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let maker = surface(ctx.dll(), API, core)?.owner.face;
    let known = device(ctx.dll(), API, maker)?.screen_dc;
    let screen = match known {
        Some(screen) => screen,
        None => super::needs::screen_dc(ctx)?.0,
    };
    device_mut(ctx.dll_mut(), API, maker)?.screen_dc = Some(screen);
    let face = surface_face(ctx, API, core, SurfaceVersion::First)?;
    lend(ctx, API, out.get(), face)?;
    write_out(ctx, API, device_dc.get(), &screen.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 参照機の識別 (nvldumd.dll・NVIDIA GeForce RTX 2080 Ti) を、呼んだ版の構造の大きさだけ書いて DD_OK。
///   NULL なら E_INVALIDARG @test(sake::guests ddquery::the_default_host_matches_windows) @test(sake::guests ddlisted::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn get_device_identifier(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, _flags): (ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetDeviceIdentifier";
    device(ctx.dll(), API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 大きさの欄の無い構造。IDirectDraw7 だけが、最後に dwWHQLLevel を持つ (ddlisted.golden)。
    let size = match draw_version(ctx.dll(), API, this.0)? {
        DrawVersion::First | DrawVersion::Second | DrawVersion::Fourth => 0x428,
        DrawVersion::Seventh => 0x42c,
    };
    let mut bytes = vec![0u8; sake::guest::host_len(size)];
    fill_caps(&mut bytes, size, DEVICE_IDENTIFIER);
    write_out(ctx, API, out.get(), &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の規則 — 列挙するモードにあれば決めて DD_OK (協調レベルは問わない)。
///   無いモードや幅・高さ・深さの 0 は E_NOTIMPL、知らない flags は E_INVALIDARG @test(sake::guests ddmode::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない @test(sake::guests ddmode::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Number, Number, Number, Number, Flags)) -> Result<Reply, End>)]
pub(super) fn set_display_mode(ctx: &mut Ctx<'_, '_, Ddraw>, (this, width, height, bpp, refresh, flags): (ComObject, Number, Number, Number, Number, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::SetDisplayMode";
    device(ctx.dll(), API, this.0)?;
    // 実機: flags は STANDARDVGAMODE (1) まで通り、未知のビットは E_INVALIDARG (ddmode.golden の sdm-flagx)。
    if flags.0 & !1 != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if refresh.0 != 0 {
        return Err(unsupported(API, DdrawCase::RefreshRate));
    }
    // 実機: 列挙するモードに無い幅・高さ・深さは E_NOTIMPL (0x80004001 — sdm-w0/h0/bpp0/bpp12/huge/bogus)。
    if !MODES.contains(&(width.0, height.0, bpp.0)) {
        return Ok(Reply::Return(0x8000_4001));
    }
    device_mut(ctx.dll_mut(), API, this.0)?.mode = (width.0, height.0, bpp.0);
    Ok(Reply::Return(DD_OK))
}

/// IDirectDraw の SetDisplayMode。リフレッシュレートと旗を受け取らない。
///
/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: リフレッシュレートと旗が 0 の [`set_display_mode`] @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない @test(sake::guests ddlegacy::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Number, Number, Number)) -> Result<Reply, End>)]
pub(super) fn set_display_mode_first(ctx: &mut Ctx<'_, '_, Ddraw>, (this, width, height, bpp): (ComObject, Number, Number, Number)) -> Result<Reply, End> {
    set_display_mode(ctx, (this, width, height, bpp, Number(0), Flags(0)))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 表示モードを参照機の既定 (2560×1440・32) に戻して DD_OK @test(sake::guests ddmode::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn restore_display_mode(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::RestoreDisplayMode";
    device(ctx.dll(), API, this.0)?;
    device_mut(ctx.dll_mut(), API, this.0)?.mode = (2560, 1440, 32);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 作ってあるオブジェクトなので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn initialize_dd(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _guid): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::Initialize";
    if not_initialized(ctx.dll(), this.0) {
        let core = core_of(ctx.dll(), this.0);
        if let Kind::Device(device) = kind_mut(ctx.dll_mut(), API, core)? {
            device.pending = false;
        }
        return Ok(Reply::Return(DD_OK));
    }
    device(ctx.dll(), API, this.0)?;
    // 実機: GUID に関わらず 0x88760005 (ddrest.golden)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 排他でなければ DDERR_NOEXCLUSIVEMODE (0x887600e1)。排他なら縮めるものの無いエミュレーションでは DD_OK @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn compact(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::Compact";
    // 実機: 排他でないとき 0x887600e1 (ddrest.golden)。
    if device(ctx.dll(), API, this.0)?.exclusive {
        Ok(Reply::Return(DD_OK))
    } else {
        Ok(Reply::Return(0x8876_00e1))
    }
}

/// # 契約
/// - 拒む: DirectDraw 本体か面でない、読めない引数か書けない出力先、深度の面の付いた面か、Flip の連鎖の裏の面か、下の段なら `End`
/// - 後: 面か出力先が NULL なら E_INVALIDARG、主面なら DDERR_CANTDUPLICATE。面の写し ([`super::Surface::duplicate`]) を、呼んだ版で作って DD_OK @test(sake::guests ddrefs::the_default_host_matches_windows) @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後や番地を書く途中で止まる @test(sake::guests ddrest::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn duplicate_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, surf, out): (ComObject, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::DuplicateSurface";
    device(ctx.dll(), API, this.0)?;
    if surf.0 == 0 || out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let version = draw_version(ctx.dll(), API, this.0)?.surface();
    let original = surface(ctx.dll(), API, surf.0)?;
    if original.is(DDSCAPS_PRIMARYSURFACE) {
        return Ok(Reply::Return(DDERR_CANTDUPLICATE));
    }
    if !original.links.all().is_empty() || matches!(original.chain, Chain::Back { .. } | Chain::Part { .. }) {
        return Err(unsupported(API, DdrawCase::DuplicateWithAttachments));
    }
    let copy = original.duplicate(this.0, version);
    let addr = new_object(ctx, version.interface(), Kind::Surface(Box::new(copy)))?;
    write_out(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 排他でなければ 0x887602b4 @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn start_mode_test(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _modes, _count, _flags): (ComObject, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::StartModeTest";
    // 実機: 排他でないとき NULL でも flags でも 0x887602b4 (ddrest.golden)。排他での試験は測っていない。
    if device(ctx.dll(), API, this.0)?.exclusive {
        return Err(unsupported(API, DdrawCase::ExclusiveTestMode));
    }
    Ok(Reply::Return(0x8876_02b4))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 排他でなければ E_INVALIDARG で timeout を変えない @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Millis)) -> Result<Reply, End>)]
pub(super) fn evaluate_mode(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _flags, _timeout): (ComObject, Flags, Millis)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::EvaluateMode";
    // 実機: 排他でないとき flags 0 でも 1 でも E_INVALIDARG、timeout は変わらない (ddrest.golden)。排他での評価は測っていない。
    if device(ctx.dll(), API, this.0)?.exclusive {
        return Err(unsupported(API, DdrawCase::ExclusiveEvaluate));
    }
    Ok(Reply::Return(E_INVALIDARG))
}
