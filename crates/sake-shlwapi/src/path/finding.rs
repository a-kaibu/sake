//! パスの中の場所を指して返す関数。

use super::*;

/// PathFindFileNameA (ファイルの名前の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::FindFileName` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_find_file_name_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathFindFileNameA", Family::Ansi, Op::FindFileName, path.get(), None)
}

/// PathFindFileNameW (ファイルの名前の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::FindFileName` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_find_file_name_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathFindFileNameW", Family::Wide, Op::FindFileName, path.get(), None)
}

/// PathFindExtensionA (拡張子の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::FindExtension` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_find_extension_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathFindExtensionA", Family::Ansi, Op::FindExtension, path.get(), None)
}

/// PathFindExtensionW (拡張子の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::FindExtension` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_find_extension_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathFindExtensionW", Family::Wide, Op::FindExtension, path.get(), None)
}

/// PathSkipRootA (根の後ろの位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::SkipRoot` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_skip_root_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathSkipRootA", Family::Ansi, Op::SkipRoot, path.get(), None)
}

/// PathSkipRootW (根の後ろの位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::SkipRoot` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_skip_root_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathSkipRootW", Family::Wide, Op::SkipRoot, path.get(), None)
}

/// PathFindNextComponentA (次の部分の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::FindNextComponent` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_find_next_component_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathFindNextComponentA", Family::Ansi, Op::FindNextComponent, path.get(), None)
}

/// PathFindNextComponentW (次の部分の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::FindNextComponent` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_find_next_component_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathFindNextComponentW", Family::Wide, Op::FindNextComponent, path.get(), None)
}

/// PathGetArgsA (引数の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::GetArgs` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_get_args_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathGetArgsA", Family::Ansi, Op::GetArgs, path.get(), None)
}

/// PathGetArgsW (引数の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::GetArgs` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_get_args_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathGetArgsW", Family::Wide, Op::GetArgs, path.get(), None)
}
