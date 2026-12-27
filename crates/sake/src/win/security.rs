//! SECURITY_ATTRIBUTES の引数 (CreateFileA など、CRT の fopen が渡す形)。

use crate::win::portable::SecurityIn;
use crate::win::word::Word;
use crate::win::cases::CoreCase;
use crate::win::abi::{self, Guest};
use crate::end::End;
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
#[flux_rs::spec(fn(kome::ProcessId, &mut Env, &str, SecurityIn) -> Result<bool, End>)]
pub fn attributes(process: kome::ProcessId, env: &mut Env<'_>, api: &'static str, security: SecurityIn) -> Result<bool, End> {
    // 32 ビットは {nLength, lpSecurityDescriptor, bInheritHandle} が 4 バイトずつ、x64 は記述子が 8 バイト目から 8 バイト、継承の印が 16 バイト目。
    let mut bytes = [0u8; 24];
    let size = match security.width() {
        Word::Narrow => 12,
        Word::Wide => 24,
    };
    let Some(read) = bytes.get_mut(..size) else { return Err(unsupported(api, CoreCase::UnreadableSecurityAttributes)) };
    if abi::read_into(process, env, security.at(), read).or_fault()?.is_err() {
        return Err(unsupported(api, CoreCase::UnreadableSecurityAttributes));
    }
    let (descriptor, [i0, i1, i2, i3]) = match (security.width(), bytes) {
        (Word::Narrow, [_, _, _, _, d0, d1, d2, d3, i0, i1, i2, i3, ..]) => (u64::from(u32::from_le_bytes([d0, d1, d2, d3])), [i0, i1, i2, i3]),
        (Word::Wide, [_, _, _, _, _, _, _, _, d0, d1, d2, d3, d4, d5, d6, d7, i0, i1, i2, i3, ..]) => (u64::from_le_bytes([d0, d1, d2, d3, d4, d5, d6, d7]), [i0, i1, i2, i3]),
    };
    if descriptor != 0 {
        return Err(unsupported(api, CoreCase::SecurityDescriptorGiven));
    }
    match u32::from_le_bytes([i0, i1, i2, i3]) {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(unsupported(api, CoreCase::InheritFlagNotZeroOrOne)),
    }
}
