//! IPicture の `get_*`。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{put, refused};
use crate::picture::Gallery;
use crate::safearray::S_OK;

/// PICTYPE_BITMAP。
const PICTYPE_BITMAP: u16 = 1;

/// `IPicture::get_Handle(自分, 出力先)`。
///
/// # 契約
/// - 拒む: 絵でない、NULL か書けない出力先は `Unsupported`
/// - 後: ビットマップのハンドルを書いて S_OK。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_handle(mut state: Gallery<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let picture = state.pictures.picture(this.0).map_err(refused)?;
    put(&mut state.guest, out, &picture.bitmap.0.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}

/// `IPicture::get_Type(自分, 出力先)`。
///
/// # 契約
/// - 拒む: 絵でない、NULL か書けない出力先は `Unsupported`
/// - 後: PICTYPE_BITMAP の 16 ビットを書いて S_OK。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_type(mut state: Gallery<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    state.pictures.picture(this.0).map_err(refused)?;
    put(&mut state.guest, out, &PICTYPE_BITMAP.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}

/// `IPicture::get_Width(自分, 出力先)`。
///
/// # 契約
/// - 拒む: 絵でない、NULL か書けない出力先は `Unsupported`
/// - 後: HIMETRIC の幅を書いて S_OK。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_width(mut state: Gallery<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let (width, _) = state.pictures.picture(this.0).map_err(refused)?.himetric;
    put(&mut state.guest, out, &width.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}

/// `IPicture::get_Height(自分, 出力先)`。
///
/// # 契約
/// - 拒む: 絵でない、NULL か書けない出力先は `Unsupported`
/// - 後: HIMETRIC の高さを書いて S_OK。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_height(mut state: Gallery<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let (_, height) = state.pictures.picture(this.0).map_err(refused)?.himetric;
    put(&mut state.guest, out, &height.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}
