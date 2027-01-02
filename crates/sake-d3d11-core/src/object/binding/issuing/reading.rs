//! 写す画素と箱をゲストのメモリから読む。

use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::cases::D3d11CoreCase;
use crate::copy::{Count, Region, Strides, region, rows, starts};
use crate::unit::Unit;

/// 読む前に取る入れ物のバイト数の上限。
const READ_AHEAD: usize = 1 << 20;

/// ゲストのメモリに行で並んだ画素。
#[derive(Clone, Copy, Debug)]
pub struct Rows {
    /// 最初の行の番地。
    pub at: Va,
    /// 行の歩幅。
    pub row: DataLength,
    /// 面の歩幅。
    pub slice: DataLength,
}

/// ゲストの `memory` から、寸法 `size` の画素を、詰めた行の並びに読む。
///
/// # 契約
/// - 拒む: 寸法か位置があふれるか、読めない番地
/// - 後: 面・行の順に詰めたバイト列。歩幅 0 は同じ行を繰り返す @test(sake_d3d11_core::object::binding::tests::issuing::rows_are_packed) @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// # Errors
///
/// 寸法か位置があふれるか、読めない番地なら `Halt`。
pub fn gather(guest: &mut Guest<'_>, unit: Unit, size: [u32; 3], memory: Rows) -> Result<Vec<u8>, Halt> {
    let bad = || Halt::Refused(D3d11CoreCase::BadPointer.into());
    let (len, high, deep) = rows(unit, size).ok_or_else(bad)?;
    let len = usize::try_from(len).map_err(|_| bad())?;
    let places = starts(memory.at.get(), Strides { row: memory.row.0, slice: memory.slice.0 }, Count { high, deep }).ok_or_else(bad)?;
    // 行ごとの入れ物を作らず、詰めた並びの末尾へ直に読む。読めない番地で止まる前に大きくは取らない。
    let mut all = Vec::with_capacity(len.saturating_mul(places.len()).min(READ_AHEAD));
    for place in places {
        let read = all.len();
        all.resize(read.checked_add(len).ok_or_else(bad)?, 0);
        guest.read_into(Va::new(place), all.get_mut(read..).ok_or_else(bad)?)?;
    }
    Ok(all)
}

/// ゲストの D3D11_BOX (NULL なら `whole` の全体)。
///
/// # 契約
/// - 拒む: 読めない番地
/// - 後: 空か逆さの箱は `None`、他は範囲 @test(sake_d3d11_core::object::binding::tests::issuing::a_null_box_is_the_whole_level) @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// # Errors
///
/// 読めない番地なら `Halt`。
pub fn read_box(guest: &mut Guest<'_>, corners: Va, whole: [u32; 3]) -> Result<Option<Region>, Halt> {
    Ok(if corners.get() == 0 { Some(([0; 3], whole)) } else { region(guest.words(corners)?) })
}
