//! 装置に据えるシェーダー。
//!
//! 実機 (guest/d3d9bind.golden): 据えても見せる参照は増えず、読むと一つ増える。

use sake_num::{Absent, OrAbsent as _};
use sake_shader::validate::Stage;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::set_value;
use crate::common::D3D_OK;
use crate::common::lives::{Cleanup, retain};
use crate::common::reclaim::Reclaiming;
use crate::d3d9::calling::{Calling, device, kind, raise_words, refused, stopped};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::object::Kind;
use crate::d3d9::state::Key;

#[cfg(test)]
mod tests;

/// 種類 `PIXEL` のシェーダーを据える状態。
const fn key<const PIXEL: bool>() -> Key {
    if PIXEL { Key::PixelShader } else { Key::VertexShader }
}

/// IDirect3DDevice9::SetVertexShader (`PIXEL` が偽) と SetPixelShader (真) の、答えと返すもの。
pub struct SetShader<const PIXEL: bool>;

/// IDirect3DDevice9::SetVertexShader。
pub type SetVertexShader = SetShader<false>;
/// IDirect3DDevice9::SetPixelShader。
pub type SetPixelShader = SetShader<true>;

impl<const PIXEL: bool> Reclaiming for SetShader<PIXEL> {
    type Args = (ComObject, ComObject);
    type State<'a> = Calling<'a>;

    /// シェーダーを据える。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、NULL でもその種類のシェーダーでもないものなら止まる
    /// - 後: シェーダーが据わる (NULL なら固定の計算に戻る)。前に据えていた参照の無いシェーダーは消える。見せる参照は変わらない @test(tests::a_bound_shader_reads_back_with_a_reference)
    fn run(state: Calling<'_>, (this, shader): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        if shader.0 != 0 {
            let stage = if PIXEL { Stage::Pixel } else { Stage::Vertex };
            let Kind::Shader(found) = kind(state.objects, shader.0)? else {
                return Err(refused(D3d9Case::NotShader));
            };
            if found.stage() != stage {
                return Err(refused(D3d9Case::NotShader));
            }
        }
        Ok((D3D_OK, set_value(state.objects, this.0, key::<PIXEL>(), shader.0.into())?))
    }
}

/// IDirect3DDevice9::GetVertexShader (`PIXEL` が偽) と GetPixelShader (真)。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 据えたシェーダー (無ければ NULL) を書き、その参照が一つ増える。書けない出力先ならアクセス違反の例外で、参照は変わらない @test(tests::a_bound_shader_reads_back_with_a_reference)
/// - 失敗: 変えうる objects — 書いた後で参照の数があふれて止まる
/// - 順序: 書いてから参照を増やす
pub fn get_shader<const PIXEL: bool>(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let bound = device(objects, this.0)?.state.bound(key::<PIXEL>());
    raise_words(&mut guest, out, &[bound.absent(Absent::Unset, 0)])?;
    if let Some(shader) = bound {
        retain(objects, shader).map_err(stopped)?;
    }
    Ok(Answer::new(D3D_OK))
}
