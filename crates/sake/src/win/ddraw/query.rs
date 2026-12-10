//! IDirectDraw7 の照会 — GetCaps・GetDisplayMode・EnumSurfaces・GetFourCCCodes。
//!
//! 実機の測定: GetCaps は DDCAPS の大きさが 0x13c・0x16c・0x17c のときだけ成功し、NULL や
//! 大きさ欄の合わない構造は E_INVALIDARG (ddcaps.golden)。能力の値は参照機の答えを写す。
//! GetDisplayMode は参照機の表示 (2560×1440・32bpp) を答える。EnumSurfaces は DOESEXIST の
//! 組み合わせを要し、面は作ったのと逆の順で列挙する。GetFourCCCodes は DD_OK で個数を変えない。

use super::api::{DD_OK, E_INVALIDARG, device, read_word, write_out};
use super::surface::describe;
use super::Kind;
use crate::end::End;
use crate::win::api::At;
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
pub(super) fn get_caps(win: &mut Windows, env: &mut Env<'_>, _: At, [this, driver, hel]: [u32; 3]) -> Result<Reply, End> {
    device(win, API_CAPS, this)?;
    if driver == 0 && hel == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 大きさの欄が 0x13c・0x16c・0x17c のいずれかでなければ E_INVALIDARG。先に両方確かめてから書く。
    let mut sides = Vec::new();
    for (target, table) in [(driver, CAPS_DRIVER), (hel, CAPS_HEL)] {
        if target != 0 {
            let size = read_word(win, env, API_CAPS, target)?;
            if !matches!(size, 0x13c | 0x16c | 0x17c) {
                return Ok(Reply::Return(E_INVALIDARG));
            }
            sides.push((target, table, size));
        }
    }
    for (target, table, size) in sides {
        let mut out = vec![0u8; usize::try_from(size).unwrap_or(0)];
        fill_caps(&mut out, size, table);
        write_out(win, env, API_CAPS, target, &out)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の表示 (2560×1440・32bpp) を構造に書いて DD_OK @test(sake::ddcaps ddcaps::the_ddcaps_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_display_mode(win: &mut Windows, env: &mut Env<'_>, _: At, [this, desc]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetDisplayMode";
    device(win, API, this)?;
    // 実機の答え (ddcaps.golden): dwFlags=0x4100e、縦横 2560×1440、形式の欄は bpp=32・flags=0x40 (RGB)。
    let mut out = [0u8; 0x7c];
    out[0..4].copy_from_slice(&0x7cu32.to_le_bytes());
    out[4..8].copy_from_slice(&0x4100eu32.to_le_bytes());
    out[8..12].copy_from_slice(&0x5a0u32.to_le_bytes());
    out[12..16].copy_from_slice(&0xa00u32.to_le_bytes());
    out[0x48..0x4c].copy_from_slice(&0x20u32.to_le_bytes());
    out[0x4c..0x50].copy_from_slice(&0x40u32.to_le_bytes());
    out[0x54..0x58].copy_from_slice(&32u32.to_le_bytes());
    write_out(win, env, API, desc, &out)?;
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

/// 面をひとつ列挙して呼び返しを呼ぶ。`rest` は残りの面のアドレス (先頭が今呼ぶ面)。
///
/// # 契約
/// - 前: `rest` の先頭は面のオブジェクト
/// - 拒む: `rest` が空か先頭が面でなければ `End` (前を破ったときだけ)
/// - 後: 面と説明で呼び返しを呼び、続きは残りの面
/// - 変える: なし
/// - 失敗: 何も変えない
fn call_surface(win: &Windows, target: u32, ctx: u32, rest: Vec<u32>) -> Result<Reply, End> {
    let (&surface, remaining) = rest.split_first().ok_or(crate::win::state("列挙の面の並び"))?;
    let object = win.ddraw.objects.get(&surface).ok_or(crate::win::state("列挙の面のオブジェクト"))?;
    let Kind::Surface(surface_object) = &object.kind else {
        return Err(crate::win::state("列挙の面の種類"));
    };
    let args = vec![Arg::Value(surface), Arg::Block(describe(surface_object, 0)), Arg::Value(ctx)];
    Ok(Reply::Call(Callback { target, args, then: Then::DDrawEnumSurfaces { target, ctx, rest: remaining.to_vec() } }))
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
    let surfaces: Vec<u32> = win
        .ddraw
        .objects
        .iter()
        .filter(|(_, object)| matches!(object.kind, Kind::Surface(_)))
        .map(|(&at, _)| at)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if surfaces.is_empty() {
        return Ok(Reply::Return(DD_OK));
    }
    call_surface(win, target, ctx, surfaces)
}

/// 呼び返しが戻った後。0 ならそこで止めて DD_OK、残りが無くても DD_OK。
///
/// # 契約
/// - 前: なし
/// - 拒む: `rest` の先頭が面でなければ `End` (前を破ったときだけ)
/// - 後: 結果が 0 か残りが無ければ DD_OK、さもなければ次の面を呼ぶ @test(sake::ddcaps ddcaps::the_ddcaps_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::ddcaps ddcaps::the_ddcaps_scenario_matches_windows)
pub fn enum_surfaces_returned(win: &mut Windows, _: &mut Env<'_>, target: u32, ctx: u32, rest: Vec<u32>, result: u32) -> Result<Reply, End> {
    if result == 0 || rest.is_empty() {
        return Ok(Reply::Return(DD_OK));
    }
    call_surface(win, target, ctx, rest)
}
