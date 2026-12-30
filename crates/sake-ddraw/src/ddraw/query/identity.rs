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

