//! IDirectDraw7 の照会 — GetCaps・GetDisplayMode・EnumSurfaces・GetFourCCCodes。
//!
//! 実機の測定: GetCaps は DDCAPS の大きさが 0x13c・0x16c・0x17c のときだけ成功し、NULL や
//! 大きさ欄の合わない構造は E_INVALIDARG (ddcaps.golden)。能力の値は参照機の答えを写す。
//! GetDisplayMode は参照機の表示 (2560×1440・32bpp) を答える。EnumSurfaces は DOESEXIST の
//! 組み合わせを要し、面は作ったのと逆の順で列挙する。GetFourCCCodes は DD_OK で個数を変えない。

use super::api::{DD_OK, E_INVALIDARG, chain_crash, device, device_mut, new_object, read_in, read_word, surface, write_out};
use super::vtables::IDIRECTDRAWSURFACE7;
use super::surface::describe;
use super::Kind;
use crate::end::End;
use kome::Resource;
use crate::win::api::{At, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::{Env, Reply, Windows};

const API_CAPS: &str = "IDirectDraw7::GetCaps";

/// CAPS7_DRIVER — 参照機の答え (ddcaps.golden)。欄は DWORD の番号と値。
const CAPS_DRIVER: &[(usize, u32)] = &[
    (0, 0x0000017c),
    (1, 0x85d007c1),
    (2, 0xa06ab200),
    (3, 0x00000200),
    (4, 0x000154e0),
    (15, 0xffff0000),
    (16, 0xff1e0000),
    (19, 0x00000018),
    (31, 0x00001000),
    (33, 0x3046727c),
    (43, 0x00000040),
    (52, 0x00001000),
    (54, 0x00000040),
    (63, 0x00001000),
    (79, 0x85d007c1),
    (80, 0xa062b200),
    (81, 0x00000200),
    (82, 0x000154e0),
    (89, 0x00001000),
    (91, 0x3046727c),
    (92, 0x00000200),
];

/// CAPS7_HEL — 参照機の HEL の答え (ddcaps.golden)。
const CAPS_HEL: &[(usize, u32)] = &[
    (0, 0x0000017c),
    (1, 0xf4c08241),
    (2, 0x00000001),
    (3, 0x00000200),
    (4, 0x0003fce3),
    (6, 0x00000347),
    (14, 0x00000400),
    (25, 0x00000001),
    (31, 0x00001000),
    (32, 0x80000000),
    (33, 0x00421350),
    (43, 0xf4c08241),
    (44, 0x00000200),
    (45, 0x0003fce3),
    (46, 0x00000001),
    (52, 0x00001000),
    (53, 0x80000000),
    (54, 0xf4c08241),
    (55, 0x00000200),
    (56, 0x0003fce3),
    (57, 0x00000001),
    (63, 0x00001000),
    (64, 0x80000000),
    (65, 0xf4c08241),
    (66, 0x00000200),
    (67, 0x0003fce3),
    (68, 0x00000001),
    (74, 0x00001000),
    (75, 0x80000000),
    (79, 0xf4c08241),
    (80, 0x00000001),
    (81, 0x00000200),
    (82, 0x0003fce3),
    (83, 0x00000001),
    (89, 0x00001000),
    (90, 0x80000000),
    (91, 0x00421350),
    (92, 0x00000200),
];

/// ひとつの構造に能力を書く。大きさに収まる欄だけ書く。
///
/// # 契約
/// - 前: `out` は `size` バイトの領域
/// - 拒む: なし
/// - 後: 表の収まる欄が `out` に入る
/// - 変える: out
/// - 失敗: 何も変えない
fn fill_caps(out: &mut [u8], size: u32, table: &[(usize, u32)]) {
    let size = usize::try_from(size).unwrap_or(0);
    for &(index, value) in table {
        let at = index.wrapping_mul(4);
        if at.wrapping_add(4) <= size && let Some(slot) = out.get_mut(at..at.wrapping_add(4)) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の答えを構造に書いて DD_OK。大きさの合わない構造や NULL なら E_INVALIDARG @test(sake::ddcaps ddcaps::the_ddcaps_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_caps(win: &mut Windows, env: &mut Env<'_>, at: At, [this, driver, hel]: [u32; 3]) -> Result<Reply, End> {
    device(win, API_CAPS, this)?;
    if driver == 0 && hel == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 大きさの欄が 0x13c・0x16c・0x17c のいずれかでなければ E_INVALIDARG。先に両方確かめてから書く。
    let mut sides = Vec::new();
    for (target, table) in [(driver, CAPS_DRIVER), (hel, CAPS_HEL)] {
        if target != 0 {
            let size = match read_word(win, env, at, API_CAPS, target)? {
                Ok(size) => size,
                Err(reply) => return Ok(reply),
            };
            if !matches!(size, 0x13c | 0x16c | 0x17c) {
                return Ok(Reply::Return(E_INVALIDARG));
            }
            sides.push((target, table, size));
        }
    }
    for (target, table, size) in sides {
        let mut out = vec![0u8; usize::try_from(size).unwrap_or(0)];
        fill_caps(&mut out, size, table);
        if !write_out(win, env, API_CAPS, target, &out)? {
            return Ok(Reply::Return(E_INVALIDARG));
        }
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の表示 (2560×1440・32bpp) を構造に書いて DD_OK @test(sake::ddcaps ddcaps::the_ddcaps_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_display_mode(win: &mut Windows, env: &mut Env<'_>, at: At, [this, desc]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetDisplayMode";
    // 実機: 本体でないオブジェクトを渡すと、本体の内部の欄を指し子として辿って access violation
    // (membad プローブの comkind.getdm_surf)。欄を読んでその先を読む連鎖を真似る。
    if win.ddraw.objects.get(&this).is_some() && device(win, API, this).is_err() {
        return chain_crash(win, env, at, API, this.wrapping_add(4));
    }
    device(win, API, this)?;
    // 実機の答え (ddcaps.golden): dwFlags=0x4100e。縦横と深さは SetDisplayMode で変わる (ddmode.golden)。
    let (width, height, bpp) = device(win, API, this)?.mode;
    let mut out = [0u8; 0x7c];
    out[0..4].copy_from_slice(&0x7cu32.to_le_bytes());
    out[4..8].copy_from_slice(&0x4100eu32.to_le_bytes());
    out[8..12].copy_from_slice(&height.to_le_bytes());
    out[12..16].copy_from_slice(&width.to_le_bytes());
    out[0x48..0x4c].copy_from_slice(&0x20u32.to_le_bytes());
    out[0x4c..0x50].copy_from_slice(&0x40u32.to_le_bytes());
    out[0x54..0x58].copy_from_slice(&bpp.to_le_bytes());
    if !write_out(win, env, API, desc, &out)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機どおり DD_OK。個数は呼んだ側の値のまま @test(sake::ddcaps ddcaps::the_ddcaps_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn get_four_cc_codes(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _count, _codes]: [u32; 3]) -> Result<Reply, End> {
    device(win, "IDirectDraw7::GetFourCCCodes", this)?;
    Ok(Reply::Return(DD_OK))
}

const API_ENUM: &str = "IDirectDraw7::EnumSurfaces";

/// 面をひとつ列挙して呼び返しを呼ぶ。`rest` は残りの面のアドレス (末尾が今呼ぶ面)。
///
/// # 契約
/// - 前: `rest` の末尾は面のオブジェクト
/// - 拒む: `rest` が空か末尾が面でなければ `End` (前を破ったときだけ)
/// - 後: 面と説明で呼び返しを呼び、続きは残りの面
/// - 変える: なし
/// - 失敗: 何も変えない
fn call_surface(win: &Windows, target: u32, ctx: u32, mut rest: Vec<u32>) -> Result<Reply, End> {
    let surface = rest.pop().ok_or(crate::win::state("列挙の面の並び"))?;
    let object = win.ddraw.objects.get(&surface).ok_or(crate::win::state("列挙の面のオブジェクト"))?;
    let Kind::Surface(surface_object) = &object.kind else {
        return Err(crate::win::state("列挙の面の種類"));
    };
    let args = vec![Arg::Value(surface), Arg::Block(describe(surface_object, 0)), Arg::Value(ctx)];
    Ok(Reply::Call(Callback { target, args, then: Then::DDrawEnumSurfaces { target, ctx, rest } }))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機どおり面を作ったのと逆の順で呼び返す。呼び返しが NULL か、探索と実在の
///   組み合わせでない旗なら E_INVALIDARG @test(sake::ddcaps ddcaps::the_ddcaps_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::ddcaps ddcaps::the_ddcaps_scenario_matches_windows)
pub(super) fn enum_surfaces(win: &mut Windows, _: &mut Env<'_>, _: At, [this, flags, _desc, ctx, target]: [u32; 5]) -> Result<Reply, End> {
    device(win, API_ENUM, this)?;
    if target == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 探索の旗 (ALL/MATCH/NOMATCH) だけでは E_INVALIDARG。CANBECREATED か DOESEXIST を伴う。
    let search = flags & 0x7;
    let existence = flags & 0x18;
    if search == 0 || existence == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 面は作ったのと逆の順で並ぶ (ddcaps.golden — 先に 3D の面)。
    // 小さいアドレスから積み、呼び返しごとに末尾から取り出す。
    let mut surfaces = Vec::new();
    for (&at, object) in &win.ddraw.objects {
        if matches!(object.kind, Kind::Surface(_)) {
            surfaces.push(at);
        }
    }
    if surfaces.is_empty() {
        return Ok(Reply::Return(DD_OK));
    }
    call_surface(win, target, ctx, surfaces)
}

/// 呼び返しが戻った後。0 ならそこで止めて DD_OK、残りが無くても DD_OK。
///
/// # 契約
/// - 前: なし
/// - 拒む: `rest` の末尾が面でなければ `End` (前を破ったときだけ)
/// - 後: 結果が 0 か残りが無ければ DD_OK、さもなければ次の面を呼ぶ @test(sake::ddcaps ddcaps::the_ddcaps_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::ddcaps ddcaps::the_ddcaps_scenario_matches_windows)
pub fn enum_surfaces_returned(win: &mut Windows, _: &mut Env<'_>, target: u32, ctx: u32, rest: Vec<u32>, result: u32) -> Result<Reply, End> {
    if result == 0 || rest.is_empty() {
        return Ok(Reply::Return(DD_OK));
    }
    call_surface(win, target, ctx, rest)
}

const API_MODES: &str = "IDirectDraw7::EnumDisplayModes";

/// 参照機の表示モードの表 (ddenum.golden) — 幅・高さ・深さ。全部 32 ビット。
const MODES: &[(u32, u32, u32)] = &[
    (640, 480, 32),
    (720, 480, 32),
    (720, 576, 32),
    (800, 600, 32),
    (1024, 768, 32),
    (1152, 864, 32),
    (1176, 664, 32),
    (1280, 720, 32),
    (1280, 768, 32),
    (1280, 800, 32),
    (1280, 960, 32),
    (1280, 1024, 32),
    (1360, 768, 32),
    (1366, 768, 32),
    (1440, 1080, 32),
    (1600, 900, 32),
    (1600, 1024, 32),
    (1600, 1200, 32),
    (1680, 1050, 32),
    (1920, 1080, 32),
    (1920, 1200, 32),
    (1920, 1440, 32),
    (2560, 1440, 32),
    (1440, 900, 32),
    (1280, 1440, 32),];

/// モードをひとつ列挙して呼び返しを呼ぶ。
///
/// # 契約
/// - 前: `next` は MODES の範囲
/// - 拒む: `next` が MODES の外なら `End` (前を破ったときだけ)
/// - 後: モードの記述で呼び返しを呼び、続きは次のモード
/// - 変える: なし
/// - 失敗: 何も変えない
fn call_mode(next: usize, target: u32, ctx: u32, modes: &[u32]) -> Result<Reply, End> {
    let entry = modes.get(next.wrapping_mul(4)..next.wrapping_mul(4).wrapping_add(4)).ok_or(crate::win::state("列挙のモードの番号"))?;
    let (width, height, bpp, refresh) = (entry[0], entry[1], entry[2], entry[3]);
    // 記述は GetDisplayMode と同じ配置 (ddcaps.golden で測定) — 大きさ・flags・縦横と画素の形式。
    let mut desc = [0u8; 0x7c];
    desc[0..4].copy_from_slice(&0x7cu32.to_le_bytes());
    desc[4..8].copy_from_slice(&0x4100eu32.to_le_bytes());
    desc[8..12].copy_from_slice(&height.to_le_bytes());
    desc[12..16].copy_from_slice(&width.to_le_bytes());
    desc[0x18..0x1c].copy_from_slice(&refresh.to_le_bytes());
    desc[0x48..0x4c].copy_from_slice(&0x20u32.to_le_bytes());
    desc[0x4c..0x50].copy_from_slice(&0x40u32.to_le_bytes());
    desc[0x54..0x58].copy_from_slice(&bpp.to_le_bytes());
    let args = vec![Arg::Block(desc.to_vec()), Arg::Value(ctx)];
    Ok(Reply::Call(Callback { target, args, then: Then::DDrawEnumModes { target, ctx, next: next.wrapping_add(1), modes: modes.to_vec() } }))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機どおり参照機のモードを小さい順に全部呼び返す。呼び返しが NULL なら E_INVALIDARG。
///   実機は呼び返しが 0 を返しても止めない (ddenum.golden の edm-stop-n)。旗の 0x3 の外のビットや
///   大きさの違う絞り込みの記述は E_INVALIDARG (edm-f4/size0)。絞り込みはビットの設定された
///   幅・高さ・深度を厳密に比較する (edm-wh/bpp32) @test(sake::ddenum ddenum::the_ddenum_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 記述の読み出しの途中で止まる @test(sake::ddenum ddenum::the_ddenum_scenario_matches_windows)
pub(super) fn enum_display_modes(win: &mut Windows, env: &mut Env<'_>, at: At, [this, flags, desc, ctx, target]: [u32; 5]) -> Result<Reply, End> {
    device(win, API_MODES, this)?;
    if target == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 0x3 の外の旗は E_INVALIDARG (ddenum プローブの edm-f4 — ビット 4 は INVALIDARG)。
    if flags & !0x3 != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 絞り込みの記述は大きさが 0x7c と違えば E_INVALIDARG (edm-size0/size24/size78)。
    // 幅・高さ・深度は設定されたビットのものだけ厳密に比較する (edm-wh/whx/bpp32)。
    let mut want = [0u32; 3];
    let mut mask = 0u32;
    if desc != 0 {
        let bytes = match read_in(win, env, at, API_MODES, desc, 0x7c)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(reply),
        };
        if u32::from_le_bytes(bytes[0..4].try_into().map_err(|_| crate::win::state("読み込みの大きさ"))?) != 0x7c {
            return Ok(Reply::Return(E_INVALIDARG));
        }
        mask = u32::from_le_bytes(bytes[4..8].try_into().map_err(|_| crate::win::state("読み込みの大きさ"))?);
        want[0] = u32::from_le_bytes(bytes[12..16].try_into().map_err(|_| crate::win::state("読み込みの大きさ"))?);
        want[1] = u32::from_le_bytes(bytes[8..12].try_into().map_err(|_| crate::win::state("読み込みの大きさ"))?);
        want[2] = u32::from_le_bytes(bytes[0x54..0x58].try_into().map_err(|_| crate::win::state("読み込みの大きさ"))?);
    }
    // 実機: 旗 1 (DDEDM_REFRESHRATES) はモードごとにリフレッシュ率の数だけ繰り返す
    // (ddenum プローブの edm-f1r — このマシンでは 60・100・75 の 3 つ)。旗 2 は列挙に効かない。
    let mut modes = Vec::new();
    for &(width, height, bpp) in MODES {
        if mask & 0x4 != 0 && want[0] != width {
            continue;
        }
        if mask & 0x2 != 0 && want[1] != height {
            continue;
        }
        if mask & 0x1000 != 0 && want[2] != bpp {
            continue;
        }
        if flags & 1 != 0 {
            for refresh in [60u32, 100, 75] {
                modes.extend_from_slice(&[width, height, bpp, refresh]);
            }
        } else {
            modes.extend_from_slice(&[width, height, bpp, 0]);
        }
    }
    // 実機: 絞り込みに合うモードが無ければ一度も呼ばず DD_OK (edm-whx-n は 0)。
    if modes.is_empty() {
        return Ok(Reply::Return(DD_OK));
    }
    call_mode(0, target, ctx, &modes)
}

/// 呼び返しが戻った後。実機は結果に関わらず最後まで列挙する。
///
/// # 契約
/// - 前: なし
/// - 拒む: `next` が MODES の外なら `End` (前を破ったときだけ)
/// - 後: 結果に関わらず次のモードを呼び、最後なら DD_OK @test(sake::ddenum ddenum::the_ddenum_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::ddenum ddenum::the_ddenum_scenario_matches_windows)
pub fn enum_modes_returned(_win: &mut Windows, _: &mut Env<'_>, target: u32, ctx: u32, next: usize, modes: Vec<u32>, _result: u32) -> Result<Reply, End> {
    if next.wrapping_mul(4) >= modes.len() {
        return Ok(Reply::Return(DD_OK));
    }
    call_mode(next, target, ctx, &modes)
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の答え — caps に 0x1000 (DDSCAPS_TEXTURE) があれば total 0xffff0000・free 0xff1e0000、
///   なければ total 0xc0000000・free 0xbf1f0000 を書いて DD_OK @test(sake::ddenum ddenum::the_ddenum_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_available_vid_mem(win: &mut Windows, env: &mut Env<'_>, at: At, [this, caps, total, free]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetAvailableVidMem";
    device(win, API, this)?;
    let caps_word = match read_word(win, env, at, API, caps)? {
        Ok(caps_word) => caps_word,
        Err(reply) => return Ok(reply),
    };
    // 実機 (ddenum.golden): free は total よりちょうど 0xe10000 少ない。
    let (total_v, free_v) = if caps_word & 0x1000 != 0 { (0xffff0000u32, 0xff1e0000u32) } else { (0xc0000000u32, 0xbf1f0000u32) };
    if !write_out(win, env, API, total, &total_v.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !write_out(win, env, API, free, &free_v.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 走査線の番号 (0 とする) を書いて DD_OK — 実機の値は時刻で変わるので戻り値だけ測定 @test(sake::ddenum ddenum::the_ddenum_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_scan_line(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetScanLine";
    device(win, API, this)?;
    if !write_out(win, env, API, out, &0u32.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 垂直帰線の状態 (0 とする) を書いて DD_OK — 実機の値は時刻で変わるので戻り値だけ測定 @test(sake::ddenum ddenum::the_ddenum_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_vertical_blank_status(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetVerticalBlankStatus";
    device(win, API, this)?;
    if !write_out(win, env, API, out, &0u32.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// DEVICE_IDENTIFIER — 参照機の装置の識別 (ddquery.golden)。欄は DWORD の番号と値。
/// 文字列は先頭に固定で入る: szDriver 512 バイト・szDescription 512 バイト。
const DEVICE_IDENTIFIER: &[(usize, u32)] = &[
    (0, 0x646c766e),
    (1, 0x2e646d75),
    (2, 0x006c6c64),
    (3, 0x65747379),
    (4, 0x5c32336d),
    (5, 0x76697244),
    (6, 0x74537265),
    (7, 0x5c65726f),
    (8, 0x656c6946),
    (9, 0x6f706552),
    (10, 0x6f746973),
    (11, 0x6e5c7972),
    (12, 0x69645f76),
    (13, 0x67697073),
    (14, 0x666e692e),
    (15, 0x646d615f),
    (16, 0x635f3436),
    (17, 0x36323563),
    (18, 0x33636363),
    (19, 0x66373832),
    (20, 0x5c646335),
    (21, 0x646c766e),
    (22, 0x2e646d75),
    (23, 0x006c6c64),
    (128, 0x4449564e),
    (129, 0x47204149),
    (130, 0x726f4665),
    (131, 0x52206563),
    (132, 0x32205854),
    (133, 0x20303830),
    (134, 0x00006954),
    (258, 0x000010de),
    (259, 0x00001e07),
    (260, 0x37c41458),
    (261, 0x000000a1),
    (262, 0xd7b71e3e),
    (263, 0x11cf5d47),
    (264, 0x17c477e8),
    (265, 0x35cdc20e),
    (266, 0x00000001),];

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の答え — 100 (0x64) Hz を書いて DD_OK @test(sake::ddquery ddquery::the_ddquery_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_monitor_frequency(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetMonitorFrequency";
    device(win, API, this)?;
    if !write_out(win, env, API, out, &0x64u32.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機 (主面の無い・排他でない状態) は 0x887600ff で面を書かない @test(sake::ddquery ddquery::the_ddquery_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn get_gdi_surface(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _out]: [u32; 2]) -> Result<Reply, End> {
    device(win, "IDirectDraw7::GetGDISurface", this)?;
    Ok(Reply::Return(0x8876_00ff))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機 (主面の無い・排他でない状態) は 0x887600ff @test(sake::ddquery ddquery::the_ddquery_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn flip_to_gdi_surface(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    device(win, "IDirectDraw7::FlipToGDISurface", this)?;
    Ok(Reply::Return(0x8876_00ff))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機 (NULL の DC) は 0x887600ff で面を書かない @test(sake::ddquery ddquery::the_ddquery_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn get_surface_from_dc(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _dc, _out]: [u32; 3]) -> Result<Reply, End> {
    device(win, "IDirectDraw7::GetSurfaceFromDC", this)?;
    Ok(Reply::Return(0x8876_00ff))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機は大きさを検査せず、参照機の識別 (nvldumd.dll・NVIDIA GeForce RTX 2080 Ti) を
///   大きさに収まる欄まで書いて DD_OK。NULL なら E_INVALIDARG @test(sake::ddquery ddquery::the_ddquery_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_device_identifier(win: &mut Windows, env: &mut Env<'_>, at: At, [this, out, _flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetDeviceIdentifier";
    device(win, API, this)?;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 大きさの欄は検査しない (0x20 から 0x7e0 まで全部通る — ddquery.golden)。
    let size = match read_word(win, env, at, API, out)? {
        Ok(size) => size,
        Err(reply) => return Ok(reply),
    };
    let mut bytes = vec![0u8; usize::try_from(size).unwrap_or(0)];
    fill_caps(&mut bytes, size, DEVICE_IDENTIFIER);
    if !write_out(win, env, API, out, &bytes)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の規則 — 列挙するモードにあれば決めて DD_OK (協調レベルは問わない)。
///   無いモードや幅・高さ・深さの 0 は E_NOTIMPL、知らない flags は E_INVALIDARG @test(sake::ddmode ddmode::the_ddmode_scenario_matches_windows)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない @test(sake::ddmode ddmode::the_ddmode_scenario_matches_windows)
pub(super) fn set_display_mode(win: &mut Windows, _: &mut Env<'_>, _: At, [this, width, height, bpp, refresh, flags]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::SetDisplayMode";
    device(win, API, this)?;
    // 実機: flags は STANDARDVGAMODE (1) まで通り、未知のビットは E_INVALIDARG (ddmode.golden の sdm-flagx)。
    if flags & !1 != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if refresh != 0 {
        return Err(unsupported(API, "refresh のあるモード"));
    }
    // 実機: 列挙するモードに無い幅・高さ・深さは E_NOTIMPL (0x80004001 — sdm-w0/h0/bpp0/bpp12/huge/bogus)。
    if !MODES.contains(&(width, height, bpp)) {
        return Ok(Reply::Return(0x8000_4001));
    }
    device_mut(win, API, this)?.mode = (width, height, bpp);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 表示モードを参照機の既定 (2560×1440・32) に戻して DD_OK @test(sake::ddmode ddmode::the_ddmode_scenario_matches_windows)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn restore_display_mode(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::RestoreDisplayMode";
    device(win, API, this)?;
    device_mut(win, API, this)?.mode = (2560, 1440, 32);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 作ってあるオブジェクトなので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn initialize_dd(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _guid]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::Initialize";
    device(win, API, this)?;
    // 実機: GUID に関わらず 0x88760005 (ddrest.golden)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 排他でなければ DDERR_NOEXCLUSIVEMODE (0x887600e1)。排他なら縮めるものの無いエミュレーションでは DD_OK @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn compact(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::Compact";
    // 実機: 排他でないとき 0x887600e1 (ddrest.golden)。
    if device(win, API, this)?.exclusive {
        Ok(Reply::Return(DD_OK))
    } else {
        Ok(Reply::Return(0x8876_00e1))
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体か面でない、読めない引数か書けない出力先なら `End`
/// - 後: 面か出力先が NULL なら E_INVALIDARG。面の写し — 同じ画素の番地を見るもう一つのオブジェクトを作って DD_OK @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 面を作った後や番地を書く途中で止まる @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
pub(super) fn duplicate_surface(win: &mut Windows, env: &mut Env<'_>, at: At, [this, surf, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::DuplicateSurface";
    device(win, API, this)?;
    if surf == 0 || out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 登録の無い転送元は面の内部の欄を指し子として辿って access violation (membad プローブの
    // d3devict.dd7 — EvictManagedTextures として呼ばれても vtable の 7 番はこのメソッド)。連鎖を真似る。
    if win.ddraw.objects.get(&surf).is_none() {
        match crate::win::api::read_bytes::<4>(win, env, at, surf.wrapping_add(4))? {
            Ok(bytes) => {
                let next = u32::from_le_bytes(bytes);
                match crate::win::api::read_bytes::<4>(win, env, at, next)? {
                    Ok(_) => return Err(unsupported(API, "DirectDraw のオブジェクトでないポインタ")),
                    Err(reply) => return Ok(reply),
                }
            }
            Err(reply) => return Ok(reply),
        }
    }
    let mut cloned = surface(win, API, surf)?.clone();
    cloned.owns_backing = false;
    let addr = new_object(win, env, &IDIRECTDRAWSURFACE7, Kind::Surface(cloned))?;
    let children = device(win, API, this)?.children.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    device_mut(win, API, this)?.children = children;
    if !write_out(win, env, API, out, &addr.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 排他でなければ 0x887602b4 @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn start_mode_test(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _modes, _count, _flags]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::StartModeTest";
    // 実機: 排他でないとき NULL でも flags でも 0x887602b4 (ddrest.golden)。排他での試験は測っていない。
    if device(win, API, this)?.exclusive {
        return Err(unsupported(API, "排他でのモードの試験"));
    }
    Ok(Reply::Return(0x8876_02b4))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 排他でなければ E_INVALIDARG で timeout を変えない @test(sake::ddrest ddrest::the_ddrest_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn evaluate_mode(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _flags, _timeout]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::EvaluateMode";
    // 実機: 排他でないとき flags 0 でも 1 でも E_INVALIDARG、timeout は変わらない (ddrest.golden)。排他での評価は測っていない。
    if device(win, API, this)?.exclusive {
        return Err(unsupported(API, "排他での評価"));
    }
    Ok(Reply::Return(E_INVALIDARG))
}
