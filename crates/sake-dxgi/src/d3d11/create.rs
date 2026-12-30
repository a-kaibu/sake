//! 鎖の裏の面の資源と、作れない説明に返す値。ゲストの呼ぶ資源の作成は [`sake_d3d11_core::object::creating`]。

use super::store::Memory;
use sake_d3d11_core::refusal::refusal;
use sake_d3d11_core::describe::{Refused, plane};
use sake_d3d11_core::resource::{BIND_SHADER, BIND_TARGET, Resource};
use sake::end::End;
use crate::dxgi::object::ended;
use sake_raster::shading::contents::Contents;

/// 拒み方 `refused` に返す値。
///
/// # 契約
/// - 拒む: 測っていない組は `End`
/// - 後: [`refusal`] の値 @test(sake::guests d3d11make::the_default_host_matches_windows)
pub(crate) fn code(api: &'static str, refused: Refused) -> Result<u32, End> {
    refusal(refused).map_err(|halt| ended(api, halt))
}

/// 画面へ出す鎖の裏の面 (2D のテクスチャ) の、結び先 `bind` と標本の数 `samples` の、中身が 0 の資源。
///
/// # 契約
/// - 拒む: 測っていない寸法か形は `Unmeasured`、大きさが尽きれば `TooBig`
/// - 後: 1 段・1 枚の DEFAULT のテクスチャ。多い標本の面も一画素に一つだけ持つ @test(sake::guests dxgilegacy::the_default_host_matches_windows)
pub(crate) fn chain_buffer([width, height]: [u32; 2], format: u32, bind: u32, samples: u32) -> Result<Resource<Memory>, Refused> {
    let resource = plane([width, height, 1, 1, format, samples, 0, 0, bind, 0, 0])?;
    let len = resource.allocation().and_then(|len| usize::try_from(len).ok());
    let len = len.ok_or(Refused::TooBig)?;
    Ok(resource.holding(Memory::Host(Contents::of(vec![0; len]))))
}

/// 描く先とシェーダの資源になる、標本が一つの裏の面 ([`chain_buffer`])。
///
/// # 契約
/// - 拒む: [`chain_buffer`] の拒むもの
/// - 後: [`chain_buffer`] の資源 @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub(crate) fn back_buffer(size: [u32; 2], format: u32) -> Result<Resource<Memory>, Refused> {
    chain_buffer(size, format, BIND_SHADER | BIND_TARGET, 1)
}
