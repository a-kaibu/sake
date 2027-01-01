//! 道筋の種類と綴りを調べる (shell32 の `ShellExecute` が使う)。

use sake::end::End;
use sake::host::HostPath;
use sake::text::Wide;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::look::Kind;
use sake::win::kernel32::path::Ending;
use crate::folders::refused;
use crate::look::kind_of;
use crate::path::{current_units, resolve_wide};

/// 名前 `units` の道筋を、相対の名前は `base` から読む。
///
/// # 契約
/// - 拒む: 扱わない形の名前と名前の誤りは `api` の `Unsupported`
/// - 後: 道筋 @test(sake::guests shellrun::the_default_host_matches_windows)
pub fn resolve_from(api: &'static str, units: &[u16], base: &HostPath) -> Result<HostPath, End> {
    resolve_wide(&Wide::new(units.to_vec()), base).map_err(|error| refused(api, error))
}

/// 道筋の、ドライブから書いた名前の UTF-16 の単位。
#[must_use]
pub fn full_name(path: &HostPath) -> Vec<u16> {
    current_units(path)
}

/// 今のディレクトリ。
#[must_use]
pub fn current(ctx: &Ctx<'_, '_, Kernel32>) -> HostPath {
    ctx.dll().current_dir.clone()
}

/// 道筋 `path` のファイルかディレクトリ (無ければ `None`)。
///
/// # 契約
/// - 拒む: 無い他の失敗は `End`
/// - 後: 在れば種類 @test(sake::guests shfileop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記憶域の失敗
pub fn look(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) -> Result<Option<Kind>, End> {
    Ok(kind_of(ctx, path, Ending::Name)?.ok())
}
