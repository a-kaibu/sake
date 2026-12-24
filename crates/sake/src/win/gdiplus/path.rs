//! GDI+ の道 (GpPath) の 17 個の関数。
//!
//! 点と種類の規則は [`rules`] にある。ここはゲストの引数を確かめて、道の表 ([`objects`]) とゲストのメモリを読み書きする。
//! どの関数も最後のエラーを変えない (guest/gdippath.golden)。

mod rules;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{Coord, DataLength, EnumNumber, Extent, GpPath};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::objects::{self, whole};
use crate::win::real::Real;
use crate::win::gdiplus::status::Status;

pub(in crate::win) use self::rules::Path;
use self::rules::Node;

/// 道の関数。
pub static APIS: [Api; 17] = [
    api!(Gdiplus, "GdipAddPathEllipse", typed add_path_ellipse),
    api!(Gdiplus, "GdipAddPathEllipseI", typed add_path_ellipse_i),
    api!(Gdiplus, "GdipAddPathPolygon", typed add_path_polygon),
    api!(Gdiplus, "GdipAddPathPolygonI", typed add_path_polygon_i),
    api!(Gdiplus, "GdipAddPathRectangle", typed add_path_rectangle),
    api!(Gdiplus, "GdipAddPathRectangleI", typed add_path_rectangle_i),
    api!(Gdiplus, "GdipClonePath", typed clone_path),
    api!(Gdiplus, "GdipCreatePath", typed create_path),
    api!(Gdiplus, "GdipCreatePath2", typed create_path2),
    api!(Gdiplus, "GdipCreatePath2I", typed create_path2i),
    api!(Gdiplus, "GdipDeletePath", typed delete_path),
    api!(Gdiplus, "GdipGetPathFillMode", typed get_path_fill_mode),
    api!(Gdiplus, "GdipGetPathPoints", typed get_path_points),
    api!(Gdiplus, "GdipGetPathTypes", typed get_path_types),
    api!(Gdiplus, "GdipGetPointCount", typed get_point_count),
    api!(Gdiplus, "GdipResetPath", typed reset_path),
    api!(Gdiplus, "GdipSetPathFillMode", typed set_path_fill_mode),
];

/// 点と種類の並び から道を作る関数の始めの確かめ。
///
/// # 契約
/// - 拒む: なし
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL なら InvalidParameter、他は `None` @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: なし
fn refused_lists(ctx: &Ctx<'_, '_, Gdiplus>, (points, types): (Va, Va), out: Va) -> Option<Status> {
    match objects::refused_output(ctx, out) {
        None if points.get() == 0 || types.get() == 0 => Some(Status::InvalidParameter),
        status => status,
    }
}

/// `count` 個の点 `points` と種類 `types` の道を作り、ポインタを `out` へ書く。点の数は `real` で REAL に直す。
///
/// # 契約
/// - 拒む: [`objects::read_points`] と [`objects::give_object`] の拒むもの
/// - 後: 数が 0 か塗りの決まりが 0 でも 1 でもなければ NULL を書いて OutOfMemory、他は [`Path::of`] の道のポインタを書いて Ok (種類の並びが正しくなければ点の無い道)。読み書きできなければ access violation @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
///
/// 篩型で絞らない: ポインタと番号はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, Va, usize), u32, Va, fn(u32) -> Real) -> Result<Reply, End>)]
fn give_path(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (points, types, count): (Va, Va, usize), fill: u32, out: Va, real: fn(u32) -> Real) -> Result<Reply, End> {
    if count == 0 || fill > 1 {
        return objects::give_nothing(ctx, Status::OutOfMemory, out);
    }
    let points = match objects::read_points(ctx, api, (points, count), real)? {
        Ok(points) => points,
        Err(reply) => return Ok(reply),
    };
    let read = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut bytes = vec![0; count];
        memory.read(types, &mut bytes)?;
        Ok(bytes)
    })?;
    match ctx.or_raise(read) {
        Ok(types) => objects::give_object(ctx, api, Path::of(fill, &points, &types), out),
        Err(reply) => Ok(reply),
    }
}

/// 道の全ての点を `write` でバイトにして、`count` 個の点の入る `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道か出力先が NULL か数が 0 以下なら InvalidParameter、点の数より少なければ InsufficientBuffer で、どちらも出力先に触れない。他は点の分だけ書いて Ok。書けなければ access violation @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ポインタと数はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va, i32), fn(&Node, &mut Vec<u8>)) -> Result<Reply, End>)]
fn copy_out(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (path, out, count): (u32, Va, i32), write: fn(&Node, &mut Vec<u8>)) -> Result<Reply, End> {
    let path = match objects::held_for_output::<Path>(ctx, api, path, out)? {
        Ok(path) => path,
        Err(status) => return Ok(status.reply()),
    };
    let Some(room) = usize::try_from(count).ok().filter(|room| *room > 0) else { return Ok(Status::InvalidParameter.reply()) };
    if room < path.nodes.len() {
        return Ok(Status::InsufficientBuffer.reply());
    }
    let mut bytes = Vec::new();
    for node in &path.nodes {
        write(node, &mut bytes);
    }
    Ok(ctx.write_or_raise(out, &bytes)?.err().unwrap_or(Status::Ok.reply()))
}

/// 道に、位置と大きさ `place` の図形を `add` で足す。
///
/// # 契約
/// - 拒む: [`objects::held_mut`] の拒むもの
/// - 後: 道が NULL なら InvalidParameter、他は `add` の状態 @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタと数はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32, [Real; 4], fn(&mut Path, [Real; 4]) -> Status) -> Result<Reply, End>)]
fn add_shape(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, path: u32, place: [Real; 4], add: fn(&mut Path, [Real; 4]) -> Status) -> Result<Reply, End> {
    match objects::held_mut::<Path>(ctx, api, path)? {
        Ok(path) => Ok(add(path, place).reply()),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipCreatePath(塗りの決まり, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は点の無い道のポインタを書いて Ok。塗りの決まりは番号のまま持つ @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (EnumNumber, Va)) -> Result<Reply, End>)]
fn create_path(ctx: &mut Ctx<'_, '_, Gdiplus>, (fill, out): (EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreatePath";
    match objects::refused_output(ctx, out) {
        Some(status) => Ok(status.reply()),
        None => objects::give_object(ctx, API, Path::new(fill.0), out),
    }
}

/// `GdipCreatePath2(REAL の点, 種類, 数, 塗りの決まり, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_path`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL なら InvalidParameter、数が負なら NULL を書いて OutOfMemory、他は [`give_path`] の答え @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, DataLength, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_path2(ctx: &mut Ctx<'_, '_, Gdiplus>, (points, types, count, fill, out): (Va, Va, DataLength, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreatePath2";
    if let Some(status) = refused_lists(ctx, (points, types), out) {
        return Ok(status.reply());
    }
    match usize::try_from(count.0.cast_signed()) {
        Ok(count) => give_path(ctx, API, (points, types, count), fill.0, out, Real::from_bits),
        Err(_) => objects::give_nothing(ctx, Status::OutOfMemory, out),
    }
}

/// `GdipCreatePath2I(INT の点, 種類, 数, 塗りの決まり, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_path`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL なら InvalidParameter、数が負なら出力先に触れずに OutOfMemory、他は整数を最も近い REAL に直した [`give_path`] の答え @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, DataLength, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_path2i(ctx: &mut Ctx<'_, '_, Gdiplus>, (points, types, count, fill, out): (Va, Va, DataLength, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreatePath2I";
    if let Some(status) = refused_lists(ctx, (points, types), out) {
        return Ok(status.reply());
    }
    match usize::try_from(count.0.cast_signed()) {
        Ok(count) => give_path(ctx, API, (points, types, count), fill.0, out, whole),
        Err(_) => Ok(Status::OutOfMemory.reply()),
    }
}

/// `GdipClonePath(道, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、番号が尽きれば `End`
/// - 後: 道か出力先が NULL なら InvalidParameter で出力先に触れない。他は同じ塗りの決まりと点の新しい道のポインタを書いて Ok @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Va)) -> Result<Reply, End>)]
fn clone_path(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, out): (GpPath, Va)) -> Result<Reply, End> {
    const API: &str = "GdipClonePath";
    match objects::held_for_output::<Path>(ctx, API, path.0, out)? {
        Ok(path) => objects::give_object(ctx, API, path, out),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipDeletePath(道)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道が NULL なら InvalidParameter、他は道を消して Ok @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath,)) -> Result<Reply, End>)]
fn delete_path(ctx: &mut Ctx<'_, '_, Gdiplus>, (path,): (GpPath,)) -> Result<Reply, End> {
    objects::discard_object::<Path>(ctx, "GdipDeletePath", path.0)
}

/// `GdipResetPath(道)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道が NULL なら InvalidParameter、他は点を全て消し、塗りの決まりを 0 (FillModeAlternate) に戻して Ok @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath,)) -> Result<Reply, End>)]
fn reset_path(ctx: &mut Ctx<'_, '_, Gdiplus>, (path,): (GpPath,)) -> Result<Reply, End> {
    const API: &str = "GdipResetPath";
    match objects::held_mut::<Path>(ctx, API, path.0)? {
        Ok(path) => {
            *path = Path::default();
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipGetPointCount(道, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、点の数が 32 ビットを超えれば `ManyPoints`
/// - 後: 道か出力先が NULL なら InvalidParameter、他は点の数を書いて Ok @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Va)) -> Result<Reply, End>)]
fn get_point_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, out): (GpPath, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetPointCount";
    objects::tell(ctx, API, path.0, out, |path: &Path| u32::try_from(path.nodes.len()).map_err(|_| unsupported(API, GdiplusCase::ManyPoints)))
}

/// `GdipGetPathPoints(道, REAL の点の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`copy_out`] の拒むもの
/// - 後: [`copy_out`] の答えで、点ごとに二つの REAL を書く @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Va, DataLength)) -> Result<Reply, End>)]
fn get_path_points(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, points, count): (GpPath, Va, DataLength)) -> Result<Reply, End> {
    copy_out(ctx, "GdipGetPathPoints", (path.0, points, count.0.cast_signed()), |node, bytes| {
        bytes.extend_from_slice(&node.at.x.bits().to_le_bytes());
        bytes.extend_from_slice(&node.at.y.bits().to_le_bytes());
    })
}

/// `GdipGetPathTypes(道, 種類の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`copy_out`] の拒むもの
/// - 後: [`copy_out`] の答えで、点ごとに種類のバイトを書く @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Va, DataLength)) -> Result<Reply, End>)]
fn get_path_types(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, types, count): (GpPath, Va, DataLength)) -> Result<Reply, End> {
    copy_out(ctx, "GdipGetPathTypes", (path.0, types, count.0.cast_signed()), |node, bytes| bytes.push(node.kind))
}

/// `GdipGetPathFillMode(道, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道か出力先が NULL なら InvalidParameter、他は塗りの決まりの番号を書いて Ok @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Va)) -> Result<Reply, End>)]
fn get_path_fill_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, out): (GpPath, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetPathFillMode", path.0, out, |path: &Path| Ok(path.fill))
}

/// `GdipSetPathFillMode(道, 塗りの決まり)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道が NULL なら InvalidParameter、他は塗りの決まりを番号のまま持って Ok @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, EnumNumber)) -> Result<Reply, End>)]
fn set_path_fill_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, fill): (GpPath, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "GdipSetPathFillMode";
    match objects::held_mut::<Path>(ctx, API, path.0)? {
        Ok(path) => {
            path.fill = fill.0;
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipAddPathEllipse(道, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道が NULL なら InvalidParameter、他は楕円を足して Ok ([`Path::add_ellipse`]) @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Real, Real, Real, Real)) -> Result<Reply, End>)]
fn add_path_ellipse(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, x, y, width, height): (GpPath, Real, Real, Real, Real)) -> Result<Reply, End> {
    add_shape(ctx, "GdipAddPathEllipse", path.0, [x, y, width, height], Path::add_ellipse)
}

/// `GdipAddPathEllipseI(道, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道が NULL なら InvalidParameter、他は整数を最も近い REAL に直した楕円を足して Ok ([`Path::add_ellipse`]) @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
fn add_path_ellipse_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, x, y, width, height): (GpPath, Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    add_shape(ctx, "GdipAddPathEllipseI", path.0, [x.0, y.0, width.0, height.0].map(|side| Real::from_int(side.cast_signed())), Path::add_ellipse)
}

/// `GdipAddPathRectangle(道, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道が NULL なら InvalidParameter、他は長方形を足して Ok ([`Path::add_rectangle`]) @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Real, Real, Real, Real)) -> Result<Reply, End>)]
fn add_path_rectangle(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, x, y, width, height): (GpPath, Real, Real, Real, Real)) -> Result<Reply, End> {
    add_shape(ctx, "GdipAddPathRectangle", path.0, [x, y, width, height], Path::add_rectangle)
}

/// `GdipAddPathRectangleI(道, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 道が NULL なら InvalidParameter、他は整数を最も近い REAL に直した長方形を足して Ok ([`Path::add_rectangle`]) @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
fn add_path_rectangle_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, x, y, width, height): (GpPath, Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    add_shape(ctx, "GdipAddPathRectangleI", path.0, [x.0, y.0, width.0, height.0].map(|side| Real::from_int(side.cast_signed())), Path::add_rectangle)
}

/// `GdipAddPathPolygon(道, REAL の点, 数)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、点が多すぎれば `ManyPoints` の `End`
/// - 後: 道か点が NULL か三点より少なければ InvalidParameter、他は多角形を足して Ok ([`Path::add_polygon`])。読めない点があれば access violation で道は変わらない @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Va, DataLength)) -> Result<Reply, End>)]
fn add_path_polygon(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, points, count): (GpPath, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GdipAddPathPolygon";
    let Some(count) = usize::try_from(count.0.cast_signed()).ok().filter(|count| *count >= 3 && path.0 != 0 && points.get() != 0) else { return Ok(Status::InvalidParameter.reply()) };
    match objects::read_points(ctx, API, (points, count), Real::from_bits)? {
        Ok(points) => match objects::held_mut::<Path>(ctx, API, path.0)? {
            Ok(path) => Ok(path.add_polygon(&points).reply()),
            Err(status) => Ok(status.reply()),
        },
        Err(reply) => Ok(reply),
    }
}

/// `GdipAddPathPolygonI(道, INT の点, 数)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、点が多すぎれば `ManyPoints` の `End`
/// - 後: 数が負なら他の引数によらず OutOfMemory。点は NULL でも確かめずに全て読み、読めない点があれば access violation。続けて、道が NULL か三点より少なければ InvalidParameter、他は最も近い REAL に直した多角形を足して Ok ([`Path::add_polygon`]) @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Va, DataLength)) -> Result<Reply, End>)]
fn add_path_polygon_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, points, count): (GpPath, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GdipAddPathPolygonI";
    let Ok(count) = usize::try_from(count.0.cast_signed()) else { return Ok(Status::OutOfMemory.reply()) };
    match objects::read_points(ctx, API, (points, count), whole)? {
        Ok(points) => match objects::held_mut::<Path>(ctx, API, path.0)? {
            Ok(path) => Ok(path.add_polygon(&points).reply()),
            Err(status) => Ok(status.reply()),
        },
        Err(reply) => Ok(reply),
    }
}
