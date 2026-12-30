//! ビューポートの背景の深度面の問い合わせ。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::codes::DD_OK;

/// IDirect3DViewport2・3::GetBackgroundDepth。覚えたインターフェイスを参照を増やさず渡し、有るかを書く。無ければ NULL。
///
/// # Errors
///
/// ビューポートでないか、書けない出力先なら扱わない使い方。
pub fn get_background_depth(mut state: Surfaces<'_>, (this, out, valid): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let face = state.table.viewport(this.0)?.depth.map(|backdrop| backdrop.face);
    state.put_words(out, &[face.absent(Absent::Unset, 0)])?;
    state.put_words(valid, &[u32::from(face.is_some())])?;
    Ok(Answer::new(DD_OK))
}
