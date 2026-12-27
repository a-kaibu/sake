//! パスをその場で書き換える関数。

use super::*;

/// PathRemoveFileSpecA (最後の部分を消す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveFileSpec` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_remove_file_spec_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveFileSpecA", Family::Ansi, Op::RemoveFileSpec, path.get(), None)
}

/// PathRemoveFileSpecW (最後の部分を消す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveFileSpec` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_remove_file_spec_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveFileSpecW", Family::Wide, Op::RemoveFileSpec, path.get(), None)
}

/// PathRemoveBackslashA (最後の `\` を消す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveBackslash` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_remove_backslash_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveBackslashA", Family::Ansi, Op::RemoveBackslash, path.get(), None)
}

/// PathRemoveBackslashW (最後の `\` を消す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveBackslash` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_remove_backslash_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveBackslashW", Family::Wide, Op::RemoveBackslash, path.get(), None)
}

/// PathAddBackslashA (`\` を足す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::AddBackslash` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_add_backslash_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathAddBackslashA", Family::Ansi, Op::AddBackslash, path.get(), None)
}

/// PathAddBackslashW (`\` を足す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::AddBackslash` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_add_backslash_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathAddBackslashW", Family::Wide, Op::AddBackslash, path.get(), None)
}

/// PathStripPathA (ファイルの名前だけを残す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::StripPath` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_strip_path_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathStripPathA", Family::Ansi, Op::StripPath, path.get(), None)
}

/// PathStripPathW (ファイルの名前だけを残す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::StripPath` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_strip_path_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathStripPathW", Family::Wide, Op::StripPath, path.get(), None)
}

/// PathStripToRootA (根だけを残す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::StripToRoot` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_strip_to_root_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathStripToRootA", Family::Ansi, Op::StripToRoot, path.get(), None)
}

/// PathStripToRootW (根だけを残す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::StripToRoot` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_strip_to_root_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathStripToRootW", Family::Wide, Op::StripToRoot, path.get(), None)
}

/// PathRemoveExtensionA (拡張子を消す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveExtension` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_remove_extension_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveExtensionA", Family::Ansi, Op::RemoveExtension, path.get(), None)
}

/// PathRemoveExtensionW (拡張子を消す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveExtension` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_remove_extension_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveExtensionW", Family::Wide, Op::RemoveExtension, path.get(), None)
}

/// PathUnquoteSpacesA (両端の `"` を外す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::UnquoteSpaces` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_unquote_spaces_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathUnquoteSpacesA", Family::Ansi, Op::UnquoteSpaces, path.get(), None)
}

/// PathUnquoteSpacesW (両端の `"` を外す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::UnquoteSpaces` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_unquote_spaces_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathUnquoteSpacesW", Family::Wide, Op::UnquoteSpaces, path.get(), None)
}

/// PathRemoveBlanksA (前後の空白を除く)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveBlanks` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_remove_blanks_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveBlanksA", Family::Ansi, Op::RemoveBlanks, path.get(), None)
}

/// PathRemoveBlanksW (前後の空白を除く)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveBlanks` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_remove_blanks_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveBlanksW", Family::Wide, Op::RemoveBlanks, path.get(), None)
}

/// PathRemoveArgsA (引数を除く)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveArgs` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_remove_args_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveArgsA", Family::Ansi, Op::RemoveArgs, path.get(), None)
}

/// PathRemoveArgsW (引数を除く)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveArgs` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_remove_args_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveArgsW", Family::Wide, Op::RemoveArgs, path.get(), None)
}

/// PathQuoteSpacesA (空白があれば `"` で囲む)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::QuoteSpaces` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_quote_spaces_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathQuoteSpacesA", Family::Ansi, Op::QuoteSpaces, path.get(), None)
}

/// PathQuoteSpacesW (空白があれば `"` で囲む)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::QuoteSpaces` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
pub(super) fn path_quote_spaces_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathQuoteSpacesW", Family::Wide, Op::QuoteSpaces, path.get(), None)
}

/// PathAddExtensionA (拡張子が無ければ足す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::AddExtension` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn path_add_extension_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path, ext): (Va, Va)) -> Result<Reply, End> {
    run(ctx, "PathAddExtensionA", Family::Ansi, Op::AddExtension, path.get(), Some(ext.get()))
}

/// PathAddExtensionW (拡張子が無ければ足す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::AddExtension` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn path_add_extension_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path, ext): (Va, Va)) -> Result<Reply, End> {
    run(ctx, "PathAddExtensionW", Family::Wide, Op::AddExtension, path.get(), Some(ext.get()))
}

/// PathRenameExtensionA (拡張子を替える)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RenameExtension` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn path_rename_extension_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path, ext): (Va, Va)) -> Result<Reply, End> {
    run(ctx, "PathRenameExtensionA", Family::Ansi, Op::RenameExtension, path.get(), Some(ext.get()))
}

/// PathRenameExtensionW (拡張子を替える)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RenameExtension` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn path_rename_extension_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path, ext): (Va, Va)) -> Result<Reply, End> {
    run(ctx, "PathRenameExtensionW", Family::Wide, Op::RenameExtension, path.get(), Some(ext.get()))
}
