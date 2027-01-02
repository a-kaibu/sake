//! 行列の 21 個の関数。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::matrix::{Arithmetic, Carried, Change, Matrix, Mover, Order};
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::args::{DataLength, EnumNumber, GpMatrix};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use crate::objects::{Shelf, answer, give_to, held, held_mut, refused, words};

mod change;
mod create;
mod points;
#[cfg(test)]
mod tests;

pub use change::{invert_matrix, multiply_matrix, rotate_matrix, scale_matrix, set_matrix_elements, shear_matrix, translate_matrix};
pub use create::{clone_matrix, create_matrix, create_matrix2, create_matrix3, create_matrix3i, delete_matrix};
pub use points::{
    transform_matrix_points, transform_matrix_points_i, vector_transform_matrix_points, vector_transform_matrix_points_i,
};

/// 行列の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// 行列の表。
    pub matrices: &'a mut BTreeMap<u32, Matrix>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// プロセスのビット幅の丸めの向き。
    pub arithmetic: Arithmetic,
}

impl State<'_> {
    /// 新しい行列 `matrix` を渡す。
    fn give(&mut self, matrix: Matrix, out: HandleOut) -> Result<Answer, Halt> {
        give_to(Shelf { made: &mut *self.made, table: &mut *self.matrices }, &mut self.guest, matrix, out)
    }

    /// ポインタ `handle` の行列の 32 ビットの答え `ask` を `out` へ書く。
    fn tell(&mut self, handle: u32, out: Va, ask: impl FnOnce(&Matrix) -> u32) -> Result<Answer, Halt> {
        if handle == 0 || out.get() == 0 {
            return Ok(answer(Status::InvalidParameter));
        }
        let word = match held(self.matrices, handle)? {
            Ok(matrix) => ask(matrix),
            Err(status) => return Ok(answer(status)),
        };
        self.guest.write(out, &word.to_le_bytes())?;
        Ok(answer(Status::Ok))
    }
}

/// `GdipGetMatrixElements(行列, 六つの REAL の出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 行列か出力先が NULL なら InvalidParameter、他は m11, m12, m21, m22, dx, dy を書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn get_matrix_elements(mut state: State<'_>, (matrix, out): (GpMatrix, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let elements = match held(state.matrices, matrix.0)? {
        Ok(matrix) => matrix.elements().map(|element| element.bits().to_le_bytes()),
        Err(status) => return Ok(answer(status)),
    };
    state.guest.write(out, elements.as_flattened())?;
    Ok(answer(Status::Ok))
}

/// `GdipIsMatrixInvertible(行列, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 行列か出力先が NULL なら InvalidParameter、他は逆があるか ([`Matrix::inverted`]) を書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn is_matrix_invertible(mut state: State<'_>, (matrix, out): (GpMatrix, Va)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    state.tell(matrix.0, out, |matrix| u32::from(arithmetic.changed(matrix, Change::Invert).is_some()))
}

/// `GdipIsMatrixIdentity(行列, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 行列か出力先が NULL なら InvalidParameter、他は恒等とされるか ([`Matrix::is_identity`]) を書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn is_matrix_identity(mut state: State<'_>, (matrix, out): (GpMatrix, Va)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    state.tell(matrix.0, out, |matrix| u32::from(arithmetic.is_identity(matrix)))
}

/// `GdipIsMatrixEqual(行列, 比べる行列, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: どちらかの行列か出力先が NULL なら InvalidParameter、他は同じポインタか [`Matrix::equals`] なら 1 を書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn is_matrix_equal(mut state: State<'_>, (matrix, other, out): (GpMatrix, GpMatrix, Va)) -> Result<Answer, Halt> {
    let against = match held(state.matrices, other.0)? {
        Ok(against) => *against,
        Err(status) => return Ok(answer(status)),
    };
    state.tell(matrix.0, out, |elements| u32::from(matrix == other || elements.equals(&against)))
}
