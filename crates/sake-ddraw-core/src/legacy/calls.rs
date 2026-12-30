//! Direct3D の古いインターフェイスの、状態をほとんど持たない方法 (guest/d3d1old.golden・d3d1rest.golden)。

use sake_winapi::args::{ComObject, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::objects::Kind;
use crate::codes::{DD_OK, DDERR_ALREADYINITIALIZED, E_INVALIDARG, E_NOTIMPL};
use crate::handles::Swap;

/// IDirect3DMaterial::Reserve と Unreserve。E_NOTIMPL を返す。
///
/// # Errors
///
/// 無い。
pub const fn reserve_material(_: Surfaces<'_>, (_,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(E_NOTIMPL))
}

/// IDirect3DTexture::Unload。面はそのままで DD_OK。
///
/// # Errors
///
/// テクスチャの面でなければ扱わない使い方。
pub fn unload_texture(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.table.surface(state.table.core_of(this.0))?;
    Ok(Answer::new(DD_OK))
}

/// IDirect3DTexture・2::PaletteChanged。面の色は描くたびに読むので DD_OK だけを返す。
///
/// # Errors
///
/// テクスチャの面でなければ扱わない使い方。
pub fn palette_changed(state: Surfaces<'_>, (this, _, _): (ComObject, Number, Number)) -> Result<Answer, Halt> {
    unload_texture(state, (this,))
}

/// IDirect3DDevice・2::SwapTextureHandles。二つのテクスチャのハンドルを入れ替える。
///
/// # Errors
///
/// 版の古い装置でないか、テクスチャの面でなければ扱わない使い方。
pub fn swap_texture_handles(state: Surfaces<'_>, (this, first, second): (ComObject, ComObject, ComObject)) -> Result<Answer, Halt> {
    state.table.early_of(this.0)?;
    let swap = Swap { first: state.table.core_of(first.0), second: state.table.core_of(second.0) };
    for core in [swap.first, swap.second] {
        state.table.surface(core)?;
    }
    state.table.handles.swap(swap);
    Ok(Answer::new(DD_OK))
}

/// IDirect3D・ビューポート・材料・光の Initialize。作ったときに初期化済みなので DDERR_ALREADYINITIALIZED。
///
/// # Errors
///
/// 無い。
pub const fn initialize_part(_: Surfaces<'_>, (_, _): (ComObject, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(DDERR_ALREADYINITIALIZED))
}

/// IDirect3DTexture と実行バッファの Initialize。装置の後の引数が一つ多い。
///
/// # Errors
///
/// 無い。
pub const fn initialize_child(_: Surfaces<'_>, (_, _, _): (ComObject, ComObject, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(DDERR_ALREADYINITIALIZED))
}

/// IDirect3DExecuteBuffer::Validate。E_NOTIMPL で、何も書かない。
///
/// # Errors
///
/// 無い。
pub const fn validate_execute_buffer(_: Surfaces<'_>, _: (ComObject, Va, Va, Va, Number)) -> Result<Answer, Halt> {
    Ok(Answer::new(E_NOTIMPL))
}

/// IDirect3DExecuteBuffer::Optimize。引数が 0 なら E_NOTIMPL、ほかは E_INVALIDARG。
///
/// # Errors
///
/// 無い。
pub const fn optimize_execute_buffer(_: Surfaces<'_>, (_, dummy): (ComObject, Number)) -> Result<Answer, Halt> {
    Ok(Answer::new(if dummy.0 == 0 { E_NOTIMPL } else { E_INVALIDARG }))
}

/// IDirect3D3::EvictManagedTextures。sake は管理テクスチャを追い出さないので DD_OK だけを返す。
///
/// # Errors
///
/// 無い。
pub const fn evict_third(_: Surfaces<'_>, (_,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(DD_OK))
}

/// IDirect3D7::EvictManagedTextures。sake は管理テクスチャを追い出さないので DD_OK だけを返す。
///
/// # Errors
///
/// IDirect3D7 のオブジェクトでなければ扱わない使い方。
pub fn evict_managed_textures(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let Some(object) = state.table.objects.get(&this.0) else { return Err(Halt::Refused(DdrawCase::NotDirectDrawObject.into())) };
    if !matches!(object.kind, Kind::Direct3d { .. }) {
        return Err(Halt::Refused(DdrawCase::NotDirect3d7.into()))
    }
    Ok(Answer::new(DD_OK))
}
