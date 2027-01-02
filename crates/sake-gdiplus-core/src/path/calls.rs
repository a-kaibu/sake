//! 道の関数。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::path::{Node, Path};
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::args::{DataLength, EnumNumber, GpPath};
use sake_gdiplus_rules::arithmetic::Arithmetic;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::{Shelf, answer, give_to, give_nothing_to, held, held_mut, refused, rows};

mod arcs;
mod building;
mod curves;
mod shapes;
#[cfg(test)]
mod tests;

pub use arcs::{add_path_arc, add_path_arc_i, add_path_pie, add_path_pie_i};
pub use curves::{add_path_curve, add_path_curve2, add_path_curve3, add_path_closed_curve, add_path_closed_curve2, add_path_curve_i, add_path_curve2_i, add_path_curve3_i, add_path_closed_curve_i, add_path_closed_curve2_i};
pub use building::{start_path_figure, close_path_figure, close_path_figures, add_path_line, add_path_line_i, add_path_line2, add_path_line2_i, add_path_bezier, add_path_bezier_i, add_path_beziers, add_path_beziers_i};
pub use shapes::{add_path_ellipse, add_path_ellipse_i, add_path_polygon, add_path_polygon_i, add_path_rectangle, add_path_rectangle_i, add_path_rectangles, add_path_rectangles_i};

/// 道の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// 道の表。
    pub paths: &'a mut BTreeMap<u32, Path>,
    /// 単精度の計算の丸めの向き。
    pub arithmetic: Arithmetic,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl State<'_> {
    /// 道を渡す。
    fn give(&mut self, path: Path, out: HandleOut) -> Result<Answer, Halt> {
        give_to(Shelf { made: &mut *self.made, table: &mut *self.paths }, &mut self.guest, path, out)
    }

    /// 点を読む。数は `real` で REAL に直す。
    fn points(&mut self, (at, count): (Va, usize), real: impl Fn(u32) -> Real) -> Result<Vec<Point>, Halt> {
        Ok(rows(&mut self.guest, at, count)?.into_iter().map(|[x, y]| Point { x: real(x), y: real(y) }).collect())
    }

    /// 道についての 32 ビットの答え `ask` を `out` へ書く。
    fn tell(&mut self, path: GpPath, out: Va, ask: impl FnOnce(&Path) -> Result<u32, Halt>) -> Result<Answer, Halt> {
        if path.0 == 0 || out.get() == 0 {
            return Ok(answer(Status::InvalidParameter));
        }
        let word = match held(self.paths, path.0)? {
            Ok(path) => ask(path)?,
            Err(status) => return Ok(answer(status)),
        };
        self.guest.write(out, &word.to_le_bytes())?;
        Ok(answer(Status::Ok))
    }

    /// `count` 個の点 `points` と種類 `types` の道を作り、ポインタを `out` へ書く。
    fn give_listed(&mut self, (points, types, count): (Va, Va, usize), fill: u32, out: HandleOut, real: impl Fn(u32) -> Real) -> Result<Answer, Halt> {
        if count == 0 || fill > 1 {
            return give_nothing_to(&mut self.guest, Status::OutOfMemory, out);
        }
        let points = self.points((points, count), real)?;
        let types = self.guest.read_vec(types, count)?;
        self.give(Path::of(fill, &points, &types), out)
    }

    /// 道の全ての点を `write` でバイトにして、`count` 個の点の入る `out` へ書く。
    fn copy_out(&mut self, path: GpPath, out: Va, count: DataLength, write: fn(&Node, &mut Vec<u8>)) -> Result<Answer, Halt> {
        if out.get() == 0 {
            return Ok(answer(Status::InvalidParameter));
        }
        let path = match held(self.paths, path.0)? {
            Ok(path) => path,
            Err(status) => return Ok(answer(status)),
        };
        let Some(room) = usize::try_from(count.0.cast_signed()).ok().filter(|room| *room > 0) else { return Ok(answer(Status::InvalidParameter)) };
        if room < path.nodes.len() {
            return Ok(answer(Status::InsufficientBuffer));
        }
        let mut bytes = Vec::new();
        for node in &path.nodes {
            write(node, &mut bytes);
        }
        self.guest.write(out, &bytes)?;
        Ok(answer(Status::Ok))
    }
}

/// 点と種類の並びから道を作る関数の始めの確かめ。
///
/// # 契約
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL なら InvalidParameter、他は `None` @test(sake_gdiplus_core::path::calls::tests::a_listed_path_is_refused_in_order)
fn refused_lists(running: bool, (points, types): (Va, Va), out: HandleOut) -> Option<Status> {
    refused(running, &[out.at(), points, types])
}

/// `GdipCreatePath(塗りの決まり, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は点の無い道のポインタを書いて Ok。塗りの決まりは番号のまま持つ @test(sake_gdiplus_core::path::calls::tests::a_new_path_is_empty_and_keeps_the_fill_number)
pub fn create_path(mut state: State<'_>, (fill, out): (EnumNumber, HandleOut)) -> Result<Answer, Halt> {
    match refused(state.running, &[out.at()]) {
        Some(status) => Ok(answer(status)),
        None => state.give(Path::new(fill.0), out),
    }
}

/// `GdipCreatePath2(REAL の点, 種類, 数, 塗りの決まり, 出力先)`。
///
/// # 契約
/// - 拒む: 点が多過ぎれば `ManyPoints`、触れられなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL なら InvalidParameter、数が 0 か負か塗りの決まりが 0 でも 1 でもなければ NULL を書いて OutOfMemory、他は [`Path::of`] の道のポインタを書いて Ok (種類の並びが正しくなければ点の無い道) @test(sake_gdiplus_core::path::calls::tests::a_listed_path_holds_what_the_rules_make)
pub fn create_path2(mut state: State<'_>, (points, types, count, fill, out): (Va, Va, DataLength, EnumNumber, HandleOut)) -> Result<Answer, Halt> {
    if let Some(status) = refused_lists(state.running, (points, types), out) {
        return Ok(answer(status));
    }
    match usize::try_from(count.0.cast_signed()) {
        Ok(count) => state.give_listed((points, types, count), fill.0, out, Real::from_bits),
        Err(_) => give_nothing_to(&mut state.guest, Status::OutOfMemory, out),
    }
}

/// `GdipCreatePath2I(INT の点, 種類, 数, 塗りの決まり, 出力先)`。
///
/// # 契約
/// - 拒む: [`create_path2`] の拒むもの
/// - 後: [`create_path2`] と同じで、整数は最も近い REAL に直す。数が負のときは出力先に触れずに OutOfMemory @test(sake_gdiplus_core::path::calls::tests::a_listed_path_holds_what_the_rules_make)
pub fn create_path2i(mut state: State<'_>, (points, types, count, fill, out): (Va, Va, DataLength, EnumNumber, HandleOut)) -> Result<Answer, Halt> {
    if let Some(status) = refused_lists(state.running, (points, types), out) {
        return Ok(answer(status));
    }
    match usize::try_from(count.0.cast_signed()) {
        Ok(count) => {
            let arithmetic = state.arithmetic;
            state.give_listed((points, types, count), fill.0, out, |value| arithmetic.whole(value.cast_signed()))
        }
        Err(_) => Ok(answer(Status::OutOfMemory)),
    }
}

/// `GdipClonePath(道, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、番号が尽きれば `ObjectsRunOut`
/// - 後: 道か出力先が NULL なら InvalidParameter で出力先に触れない。他は同じ塗りの決まりと点の新しい道のポインタを書いて Ok @test(sake_gdiplus_core::path::calls::tests::a_clone_is_a_new_equal_path)
pub fn clone_path(mut state: State<'_>, (path, out): (GpPath, HandleOut)) -> Result<Answer, Halt> {
    if out.at().get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    match held(state.paths, path.0)? {
        Ok(path) => {
            let path = path.clone();
            state.give(path, out)
        }
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipDeletePath(道)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 道が NULL なら InvalidParameter、他は道を消して Ok @test(sake_gdiplus_core::path::calls::tests::reset_and_delete_change_only_their_path)
pub fn delete_path(state: State<'_>, (path,): (GpPath,)) -> Result<Answer, Halt> {
    if let Err(status) = held(state.paths, path.0)? {
        return Ok(answer(status));
    }
    state.paths.remove(&path.0);
    Ok(answer(Status::Ok))
}

/// `GdipResetPath(道)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 道が NULL なら InvalidParameter、他は点を全て消し、塗りの決まりを 0 (FillModeAlternate) に戻して Ok @test(sake_gdiplus_core::path::calls::tests::reset_and_delete_change_only_their_path)
pub fn reset_path(state: State<'_>, (path,): (GpPath,)) -> Result<Answer, Halt> {
    match held_mut(state.paths, path.0)? {
        Ok(path) => {
            *path = Path::default();
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipGetPointCount(道, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、点の数が 32 ビットを超えれば `ManyPoints`
/// - 後: 道か出力先が NULL なら InvalidParameter、他は点の数を書いて Ok @test(sake_gdiplus_core::path::calls::tests::the_points_and_types_are_copied_out)
pub fn get_point_count(mut state: State<'_>, (path, out): (GpPath, Va)) -> Result<Answer, Halt> {
    state.tell(path, out, |path| u32::try_from(path.nodes.len()).map_err(|_| Halt::Refused(GdiplusCase::ManyPoints.into())))
}

/// `GdipGetPathPoints(道, REAL の点の出力先, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 道か出力先が NULL か数が 0 以下なら InvalidParameter、点の数より少なければ InsufficientBuffer で、どちらも出力先に触れない。他は点ごとに二つの REAL を書いて Ok @test(sake_gdiplus_core::path::calls::tests::the_points_and_types_are_copied_out)
pub fn get_path_points(mut state: State<'_>, (path, points, count): (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    state.copy_out(path, points, count, |node, bytes| {
        bytes.extend_from_slice(&node.at.x.bits().to_le_bytes());
        bytes.extend_from_slice(&node.at.y.bits().to_le_bytes());
    })
}

/// `GdipGetPathTypes(道, 種類の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`get_path_points`] の拒むもの
/// - 後: [`get_path_points`] と同じで、点ごとに種類のバイトを書く @test(sake_gdiplus_core::path::calls::tests::the_points_and_types_are_copied_out)
pub fn get_path_types(mut state: State<'_>, (path, types, count): (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    state.copy_out(path, types, count, |node, bytes| bytes.push(node.kind))
}

/// `GdipGetPathFillMode(道, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 道か出力先が NULL なら InvalidParameter、他は塗りの決まりの番号を書いて Ok @test(sake_gdiplus_core::path::calls::tests::a_new_path_is_empty_and_keeps_the_fill_number)
pub fn get_path_fill_mode(mut state: State<'_>, (path, out): (GpPath, Va)) -> Result<Answer, Halt> {
    state.tell(path, out, |path| Ok(path.fill))
}

/// `GdipSetPathFillMode(道, 塗りの決まり)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 道が NULL なら InvalidParameter、他は塗りの決まりを番号のまま持って Ok @test(sake_gdiplus_core::path::calls::tests::a_new_path_is_empty_and_keeps_the_fill_number)
pub fn set_path_fill_mode(state: State<'_>, (path, fill): (GpPath, EnumNumber)) -> Result<Answer, Halt> {
    match held_mut(state.paths, path.0)? {
        Ok(path) => {
            path.fill = fill.0;
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}
