//! IDirectDraw の GetCaps と GetDeviceIdentifier。

use super::*;

pub(in crate::ddraw) const API_CAPS: &str = "IDirectDraw7::GetCaps";

/// CAPS7_DRIVER — 参照機の答え (ddcaps.golden)。欄は DWORD の番号と値。
pub(in crate::ddraw) const CAPS_DRIVER: &[(usize, u32)] = &[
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
pub(in crate::ddraw) const CAPS_HEL: &[(usize, u32)] = &[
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

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の答えを構造に書いて DD_OK。大きさの合わない構造や NULL なら E_INVALIDARG @test(sake::guests ddcaps::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_caps(ctx: &mut Ctx<'_, '_, Ddraw>, (this, driver, hel): (ComObject, Va, Va)) -> Result<Reply, End> {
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
        caps::fill(&mut out, sake::guest::host_len(size), table);
        write_out(ctx, API_CAPS, target, &out)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// DEVICE_IDENTIFIER — 参照機の装置の識別 (ddquery.golden)。欄は DWORD の番号と値。
/// 文字列は先頭に固定で入る: szDriver 512 バイト・szDescription 512 バイト。
pub(in crate::ddraw) const DEVICE_IDENTIFIER: &[(usize, u32)] = &[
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
/// - 後: 参照機の識別 (nvldumd.dll・NVIDIA GeForce RTX 2080 Ti) を、呼んだ版の構造の大きさだけ書いて DD_OK。
///   NULL なら E_INVALIDARG @test(sake::guests ddquery::the_default_host_matches_windows) @test(sake::guests ddlisted::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_device_identifier(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, _flags): (ComObject, Va, Flags)) -> Result<Reply, End> {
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
    caps::fill(&mut bytes, sake::guest::host_len(size), DEVICE_IDENTIFIER);
    write_out(ctx, API, out.get(), &bytes)?;
    Ok(Reply::Return(DD_OK))
}
