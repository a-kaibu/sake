//! オブジェクトの表の証明。

use super::Kind;
use crate::faces::{DrawVersion, SurfaceVersion};

/// 版ごとのインターフェイスは、作った本体を指す: 面の版・DirectDraw の版・テクスチャ・明るさの表のどの番地も、覚えた本体の番地へ戻る。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_faces_lead_to_their_core() {
    let core: u32 = kani::any();
    let surface = kani::any::<SurfaceVersion>();
    let draw = kani::any::<DrawVersion>();
    let kind = match kani::any::<u8>() {
        0 => Kind::SurfaceFace { core, version: surface },
        1 => Kind::DrawFace { core, version: draw },
        2 => Kind::Texture { core },
        _other => Kind::Gamma { core },
    };
    assert_eq!(kind.core(), Some(core));
    core::mem::forget(kind);
}
