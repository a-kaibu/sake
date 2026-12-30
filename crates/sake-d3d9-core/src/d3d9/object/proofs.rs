//! Direct3D 9 のオブジェクトの種類の関数の表の証明。Windows 実機との照合は guest/d3d9init.c の縦断試験。

use sake_shader::validate::Stage;
use sake_winapi::guest::Va;

use super::{Buffer, ComKind, Kind, Surface};
use crate::d3d9::declaration::Declaration;
use crate::d3d9::shader::Shader;

/// 段の面か、中身の要らない種類の一つ。
fn any_kind() -> Kind {
    let buffer = || Buffer { device: kani::any(), length: kani::any(), usage: kani::any(), form: kani::any(), pool: kani::any(), base: Va::new(kani::any()) };
    match kani::any::<u8>() % 6 {
        0 => Kind::Factory,
        1 => Kind::VertexBuffer(buffer()),
        5 => Kind::IndexBuffer(buffer()),
        2 => Kind::Declaration(Declaration::new(kani::any(), Vec::new())),
        4 => Kind::Shader(Shader::new(kani::any(), if kani::any() { Stage::Vertex } else { Stage::Pixel }, Vec::new())),
        _ => Kind::Surface(Surface::Level { texture: kani::any(), face: kani::any(), level: kani::any() }),
    }
}

/// インターフェイスが IDirect3D9 のものなのは工場だけで、どの種類も自分のものを得る。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_kind_interfaces() {
    let kind = any_kind();
    let own = match &kind {
        Kind::Factory => ComKind::Factory,
        Kind::VertexBuffer(_) => ComKind::VertexBuffer,
        Kind::IndexBuffer(_) => ComKind::IndexBuffer,
        Kind::Declaration(_) => ComKind::Declaration,
        Kind::Shader(shader) if matches!(shader.stage(), Stage::Vertex) => ComKind::VertexShader,
        Kind::Shader(_) => ComKind::PixelShader,
        _ => ComKind::Surface,
    };
    let made = kind.com_kind();
    assert_eq!(made, own);
    assert_eq!(made == ComKind::Factory, matches!(kind, Kind::Factory));
    std::mem::forget(kind);
}
