//! IDXGIAdapter3 と IDXGIAdapter4 の方法: 使ってよいメモリの量と DXGI_ADAPTER_DESC3。
//!
//! 実機 (guest/dxgilater.golden、CI の Windows)。量そのものは機械で変わるので、ゲストは 0 かどうかだけを見る。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Machine, describe, listed};

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// DXGI_ADAPTER_DESC3 の旗のうち、DXGI_ADAPTER_DESC1 の旗に足されるもの。
const LATER_FLAGS: u32 = 0x2C;

sake_winapi::word_args!(u32, |raw| raw;
    /// GPU の節の番号。
    Node,
    /// DXGI_MEMORY_SEGMENT_GROUP。
    Segment,
    /// 予約する量の下の語。
    ReservationLow,
    /// 予約する量の上の語。
    ReservationHigh,
);
sake_winapi::portable_low!(Node, Segment, ReservationLow, ReservationHigh);

/// IDXGIAdapter4::GetDesc3。
///
/// # 契約
/// - 拒む: アダプタでないか、書けない出力先
/// - 後: GetDesc2 の欄で、旗に 0x2C を足して書いて S_OK @test(sake_d3d11_core::object::machine::tests::descriptions_grow_by_the_version) @test(sake::guests dxgilater::the_default_host_matches_windows)
///
/// # Errors
///
/// アダプタでないか書けなければ `Halt`。
pub fn get_desc3(machine: Machine<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    describe(machine, args, |adapter| vec![adapter.flags | LATER_FLAGS, adapter.preemption, adapter.preemption])
}

/// IDXGIAdapter3::QueryVideoMemoryInfo。
///
/// # 契約
/// - 拒む: アダプタでないか、書けない出力先
/// - 後: 節 0 の DXGI_MEMORY_SEGMENT_GROUP_LOCAL は、共有のメモリを使ってよい量、その半分を予約できる量、使っている量と予約を 0 にして S_OK。NON_LOCAL はすべて 0。他の節と群は E_INVALIDARG で何も書かない @test(sake_d3d11_core::object::machine::tests::only_the_local_memory_has_a_budget) @test(sake::guests dxgilater::the_default_host_matches_windows)
///
/// # Errors
///
/// アダプタでないか書けなければ `Halt`。
pub fn query_video_memory(mut machine: Machine<'_>, (this, node, segment, out): (ComObject, Node, Segment, Va)) -> Result<Answer, Halt> {
    listed(machine.objects, this)?;
    let budget = match (node.0, segment.0) {
        (0, 0) => u64::from(machine.shared),
        (0, 1) => 0,
        _ => return Ok(Answer::new(E_INVALIDARG)),
    };
    let mut bytes = Vec::new();
    for amount in [budget, 0, budget / 2, 0] {
        bytes.extend_from_slice(&amount.to_le_bytes());
    }
    machine.guest.write(out, &bytes)?;
    Ok(Answer::new(0))
}

/// IDXGIAdapter3::SetVideoMemoryReservation。
///
/// # 契約
/// - 拒む: アダプタでない
/// - 後: CI の Windows のアダプタはどの量の予約も受けないので E_INVALIDARG @test(sake::guests dxgilater::the_default_host_matches_windows)
///
/// # Errors
///
/// アダプタでなければ `Halt`。
pub fn set_video_memory_reservation(machine: Machine<'_>, (this, ..): (ComObject, Node, Segment, ReservationLow, ReservationHigh)) -> Result<Answer, Halt> {
    listed(machine.objects, this)?;
    Ok(Answer::new(E_INVALIDARG))
}
