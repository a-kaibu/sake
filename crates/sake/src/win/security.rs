//! SECURITY_ATTRIBUTES の引数 (CreateFileA など、CRT の fopen が渡す形)。

use crate::end::End;
use crate::win::Env;
use sake_winapi::guest::Guest;
use crate::win::portable::SecurityIn;
use crate::win::step::ended;

/// SECURITY_ATTRIBUTES の継承の印 ([`sake_winapi::security::inherits`])。
///
/// # 契約
/// - 拒む: [`sake_winapi::security::inherits`] の拒むもの
/// - 後: その答え @test(sake::guests filesec::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub fn attributes(process: kome::ProcessId, env: &mut Env<'_>, api: &'static str, security: SecurityIn) -> Result<bool, End> {
    sake_winapi::security::inherits(Guest::new(env, process), security).map_err(|halt| ended(api, halt))
}
