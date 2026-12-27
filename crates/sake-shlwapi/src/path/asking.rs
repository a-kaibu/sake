//! パスについて答えるだけの関数 (PathIs…、PathGetDriveNumber)。

use super::*;

/// PathIsRelativeA (相対のパスか)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsRelative` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_relative_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsRelativeA", Family::Ansi, Op::IsRelative, path.get(), None)
}

/// PathIsRelativeW (相対のパスか)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsRelative` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_relative_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsRelativeW", Family::Wide, Op::IsRelative, path.get(), None)
}

/// PathIsUNCA (UNC のパスか)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsUnc` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_unc_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsUNCA", Family::Ansi, Op::IsUnc, path.get(), None)
}

/// PathIsUNCW (UNC のパスか)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsUnc` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_unc_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsUNCW", Family::Wide, Op::IsUnc, path.get(), None)
}

/// PathIsNetworkPathA (ネットワークの道筋か)。互換層にネットワークドライブは無いので、ドライブの文字の道筋は偽で、真になるのは UNC だけ。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: NULL は偽、他は [`run`] の `Op::IsNetworkPath` @test(sake::guests pathnet::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_network_path_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    if path.get() == 0 {
        return Ok(Reply::Return(0));
    }
    run(ctx, "PathIsNetworkPathA", Family::Ansi, Op::IsNetworkPath, path.get(), None)
}

/// PathIsNetworkPathW (ネットワークの道筋か)。互換層にネットワークドライブは無いので、ドライブの文字の道筋は偽で、真になるのは UNC だけ。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: NULL は偽、他は [`run`] の `Op::IsNetworkPath` @test(sake::guests pathnet::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_network_path_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    if path.get() == 0 {
        return Ok(Reply::Return(0));
    }
    run(ctx, "PathIsNetworkPathW", Family::Wide, Op::IsNetworkPath, path.get(), None)
}

/// PathIsRootA (根だけか)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsRoot` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_root_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsRootA", Family::Ansi, Op::IsRoot, path.get(), None)
}

/// PathIsRootW (根だけか)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsRoot` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_root_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsRootW", Family::Wide, Op::IsRoot, path.get(), None)
}

/// PathGetDriveNumberA (ドライブの番号)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::GetDriveNumber` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_get_drive_number_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathGetDriveNumberA", Family::Ansi, Op::GetDriveNumber, path.get(), None)
}

/// PathGetDriveNumberW (ドライブの番号)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::GetDriveNumber` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_get_drive_number_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathGetDriveNumberW", Family::Wide, Op::GetDriveNumber, path.get(), None)
}

/// PathIsFileSpecA (区切りの無い名前か)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsFileSpec` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_file_spec_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsFileSpecA", Family::Ansi, Op::IsFileSpec, path.get(), None)
}

/// PathIsFileSpecW (区切りの無い名前か)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsFileSpec` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_file_spec_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsFileSpecW", Family::Wide, Op::IsFileSpec, path.get(), None)
}

/// PathIsUNCServerA (`\\server` か)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsUncServer` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_unc_server_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsUNCServerA", Family::Ansi, Op::IsUncServer, path.get(), None)
}

/// PathIsUNCServerW (`\\server` か)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsUncServer` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_unc_server_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsUNCServerW", Family::Wide, Op::IsUncServer, path.get(), None)
}

/// PathIsUNCServerShareA (`\\server\share` か)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsUncServerShare` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_unc_server_share_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsUNCServerShareA", Family::Ansi, Op::IsUncServerShare, path.get(), None)
}

/// PathIsUNCServerShareW (`\\server\share` か)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsUncServerShare` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_is_unc_server_share_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsUNCServerShareW", Family::Wide, Op::IsUncServerShare, path.get(), None)
}
