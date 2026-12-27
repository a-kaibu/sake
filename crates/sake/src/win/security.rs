//! SECURITY_ATTRIBUTES の引数 (CreateFileA など、CRT の fopen が渡す形)。

use crate::win::cases::CoreCase;
use crate::win::abi::{self, Guest};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::unsupported;
use crate::win::Env;

/// SECURITY_ATTRIBUTES (nLength・lpSecurityDescriptor・bInheritHandle) を確かめる。
///
/// Windows 実機の CreateFileA は
/// 記述子が NULL なら nLength (0・12・100) と bInheritHandle (0・1) に関わらず NULL の属性と同じに開く
/// (guest/filesec.golden)。継承の印は、作ったハンドルの印 ([`crate::win::handles::Handles::set_inherited`]) にする。
///
/// # 契約
/// - 拒む: 読めない属性、NULL でない記述子、0 と 1 の他の継承の印は `Unsupported`
/// - 後: 継承の印 (他は NULL の属性と同じに扱ってよい) @test(sake::guests filesec::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(kome::ProcessId, &mut Env, &str, u32) -> Result<bool, End>)]
pub fn attributes(process: kome::ProcessId, env: &mut Env<'_>, api: &'static str, security: u32) -> Result<bool, End> {
    let mut bytes = [0u8; 12];
    if abi::read_into(process, env, Va::new(security), &mut bytes).or_fault()?.is_err() {
        return Err(unsupported(api, CoreCase::UnreadableSecurityAttributes));
    }
    let [_, _, _, _, d0, d1, d2, d3, i0, i1, i2, i3] = bytes;
    if u32::from_le_bytes([d0, d1, d2, d3]) != 0 {
        return Err(unsupported(api, CoreCase::SecurityDescriptorGiven));
    }
    match u32::from_le_bytes([i0, i1, i2, i3]) {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(unsupported(api, CoreCase::InheritFlagNotZeroOrOne)),
    }
}
