//! 装置と共に作る自動の深度の面。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake_d3d9_core::d3d9::present::{AutoDepth, Present};
use sake_d3d9_core::d3d9::targets::depth_image;
use sake_raster::geom::Size;

use super::D3d9;
use super::object::{Kind, Surface, new_object};

/// 設定 `settled` の求める自動の深度の面を、見せる参照 0 で作る。
///
/// # 契約
/// - 拒む: 尽きた資源なら `End`
/// - 後: 求めていれば、裏の面の大きさの、装置 `device` の持つ新しい面の番地 @test(sake::guests d3d9init::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32, Present) -> Result<Option<u32>, End>)]
pub(super) fn automatic_depth(ctx: &mut Ctx<'_, '_, D3d9>, device: u32, settled: Present) -> Result<Option<u32>, End> {
    match settled.depth {
        AutoDepth::Made(format) => {
            let image = depth_image(format, Size { width: settled.width, height: settled.height }, [0, 0]);
            new_object(ctx, 0, Kind::Surface(Surface::Back { device, chain: None, image })).map(Some)
        }
        AutoDepth::Absent { .. } => Ok(None),
    }
}
