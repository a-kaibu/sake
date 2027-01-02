//! `GdipFillPath` と、道を作って塗る呼び出し。

use sake_geom::FillRule;
use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::path::{Node, Path};
use sake_gdiplus_rules::status::Status;
use sake_gdiplus_rules::stroke::figures;
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{GpBrush, GpGraphics, GpPath};
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;
use crate::objects::held;
use crate::paint::calls::{Order, drawing};
use crate::paint::shaped::{device, shaped};
use crate::paint::{Drawn, State};

/// 塗る道。番号の道か、呼び出しが作った点。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Source {
    /// 道の番号。
    Held(u32),
    /// ワールドの座標の点と種類。塗り方は 0。
    Made {
        /// 塗りの決まりの番号。
        fill: u32,
        /// 点と種類。
        nodes: Vec<([Real; 2], u8)>,
    },
}

impl Source {
    /// 呼び出しが作った道 `path` の点。
    pub(super) fn made(path: &Path) -> Source {
        Source::Made { fill: path.fill, nodes: path.nodes.iter().map(|node| ([node.at.x, node.at.y], node.kind)).collect() }
    }
}

/// 道 `path` を筆 `brush` で塗る。
///
/// # 契約
/// - 拒む: 塗り方が 0 と 1 でない道は `UnmeasuredFillMode`
/// - 後: 知らないポインタは状態の答え。塗り方 0 は交わりの偶奇、1 は回る向きの和 @test(sake::guests gdippath2::the_default_host_matches_windows)
pub(super) fn run(state: &mut State<'_>, ids: (u32, u32), source: &Source) -> Result<Drawn, Halt> {
    let held_path = match source {
        Source::Held(path) => match held(state.paths, *path)? {
            Ok(found) => found.clone(),
            Err(status) => return Ok(Drawn::Done(status)),
        },
        Source::Made { fill, nodes } => {
            let mut made = Path::new(*fill);
            made.nodes = nodes.iter().map(|&([x, y], kind)| Node { at: Point { x, y }, kind }).collect();
            made
        }
    };
    let rule = FillRule::numbered(held_path.fill).ok_or_else(|| Halt::Refused(GdiplusCase::UnmeasuredFillMode.into()))?;
    shaped(state, ids, |world, dots, smoothing| {
        let nodes: Vec<_> = held_path.nodes.iter().map(|node| (device(world, dots, node.at), node.kind)).collect();
        figures(&nodes, rule, smoothing)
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
        Ok(Ok(Order::Path { graphics: graphics.0, brush: brush.0, path: Source::Held(path.0) }))
    }
}
