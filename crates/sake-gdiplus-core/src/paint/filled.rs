//! `GdipFillPath`。

use sake_gdiplus_rules::status::Status;
use sake_gdiplus_rules::stroke::figures;
use sake_winapi::args::{GpBrush, GpGraphics, GpPath};
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;
use crate::objects::held;
use crate::paint::calls::{Order, drawing};
use crate::paint::shaped::{device, shaped};
use crate::paint::{Drawn, State};

/// 道 `path` を筆 `brush` で塗る。
///
/// # 契約
/// - 拒む: 塗り方が 0 と 1 でない道は `UnmeasuredFillMode`
/// - 後: 知らないポインタは状態の答え。塗り方 0 は交わりの偶奇、1 は回る向きの和 @test(sake::guests gdippath2::the_default_host_matches_windows)
pub(super) fn run(state: &mut State<'_>, ids: (u32, u32), path: u32) -> Result<Drawn, Halt> {
    let held_path = match held(state.paths, path)? {
        Ok(found) => found.clone(),
        Err(status) => return Ok(Drawn::Done(status)),
    };
    if held_path.fill > 1 {
        return Err(Halt::Refused(GdiplusCase::UnmeasuredFillMode.into()));
    }
    shaped(state, ids, |world, dots, smoothing| {
        let nodes: Vec<_> = held_path.nodes.iter().map(|node| (device(world, dots, node.at), node.kind)).collect();
        figures(&nodes, held_path.fill == 0, smoothing)
    })
}

drawing! {
    /// `GdipFillPath(描く先, 筆, 道)`。
    ///
    /// # 契約
    /// - 後: 描く先か筆か道が NULL なら InvalidParameter、他は [`run`] の答え @test(sake::guests gdippath2::the_default_host_matches_windows)
    FillPath((GpGraphics, GpBrush, GpPath)) = |_, (graphics, brush, path)| {
        if graphics.0 == 0 || brush.0 == 0 || path.0 == 0 {
            return Ok(Err(Status::InvalidParameter));
        }
        Ok(Ok(Order::Path { graphics: graphics.0, brush: brush.0, path: path.0 }))
    }
}
