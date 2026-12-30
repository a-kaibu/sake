//! 鎖の裏の面の資源と、作れない説明に返す値。ゲストの呼ぶ資源の作成は [`sake_d3d11_core::object::creating`]。

use super::store::Memory;
use sake_d3d11_core::object::chain::founding::{Backing, chain_buffer};
use sake_d3d11_core::describe::Refused;
use sake_d3d11_core::resource::{BIND_SHADER, BIND_TARGET, Resource};

/// 描く先とシェーダの資源になる、標本が一つの裏の面 (鎖の裏の面)。
///
/// # 契約
/// - 拒む: 鎖の裏の面 の拒むもの
/// - 後: 鎖の裏の面 の資源 @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub(crate) fn back_buffer(size: [u32; 2], format: u32) -> Result<Resource<Memory>, Refused> {
    chain_buffer(Backing { size, format, bind: BIND_SHADER | BIND_TARGET, samples: 1 })
}
