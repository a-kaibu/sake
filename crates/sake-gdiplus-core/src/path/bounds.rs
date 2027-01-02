//! `GdipGetPathWorldBounds`。

use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::path::Path;
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_winapi::args::{GpMatrix, GpPath};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::{answer, held};

/// 道の範囲を尋ねる関数が借りる状態。
pub struct State<'a> {
    /// 道の表。
    pub paths: &'a BTreeMap<u32, Path>,
    /// 行列の表。
    pub matrices: &'a BTreeMap<u32, Matrix>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `GdipGetPathWorldBounds(道, 出力先, 行列, ペン)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、ペンがあれば `PathBoundsPen`、書けなければ access violation
/// - 後: 道か出力先が NULL なら InvalidParameter、他は範囲の 4 個の実数を書いて Ok @test(sake::guests gdipbnd::the_default_host_matches_windows)
pub fn get_path_world_bounds(mut state: State<'_>, (path, out, matrix, pen): (GpPath, Va, GpMatrix, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let path = match held(state.paths, path.0)? {
        Ok(path) => path,
        Err(status) => return Ok(answer(status)),
    };
    let matrix = if matrix.0 == 0 {
        None
    } else {
        match held(state.matrices, matrix.0)? {
            Ok(matrix) => Some(matrix),
            Err(status) => return Ok(answer(status)),
        }
    };
    if pen.get() != 0 {
        return Err(Halt::Refused(GdiplusCase::PathBoundsPen.into()));
    }
    let mut bytes = Vec::new();
    for value in path.bounds(matrix) {
        bytes.extend(value.bits().to_le_bytes());
    }
    state.guest.write(out, &bytes)?;
    Ok(answer(Status::Ok))
}

#[cfg(test)]
mod tests;
