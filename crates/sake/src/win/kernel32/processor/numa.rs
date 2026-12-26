//! 処理器の番号、NUMA のノード、`IsWow64Process2`。
//!
//! sake は処理器を 1 つの組の 4 個、NUMA のノードを 1 個と見せる。呼んだスレッドが走る処理器の番号は、実機では呼ぶたびに変わりうる
//! (guest/numaspin.golden は範囲の中かだけを測る)。sake はいつも 0 を答える。

use super::{Wow64Target, wow64_target};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::args::Number;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::Handle;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::word::Word;

/// 処理器の番号と NUMA の関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "GetCurrentProcessorNumber", zero_without_changes),
    api!(Kernel32, "GetCurrentProcessorNumberEx", current_processor_number_ex),
    api!(Kernel32, "GetNumaHighestNodeNumber", highest_node_number),
    api!(Kernel32, "GetNumaNodeProcessorMask", node_processor_mask),
    api!(Kernel32, "GetNumaNodeProcessorMaskEx", node_processor_mask_ex),
    api!(Kernel32, "FlushProcessWriteBuffers", zero_without_changes),
    api!(Kernel32, "IsWow64Process2", is_wow64_process2),
];

/// IMAGE_FILE_MACHINE_I386。
const MACHINE_I386: u16 = 0x014C;
/// IMAGE_FILE_MACHINE_UNKNOWN (WOW64 でないプロセス)。
const MACHINE_UNKNOWN: u16 = 0;
/// IMAGE_FILE_MACHINE_AMD64。
const MACHINE_AMD64: u16 = 0x8664;

/// NUMA のノード `node` の処理器のマスク。ノードは 0 の 1 個だけ。
///
/// # 契約
/// - 後: ノード 0 はシステムの親和性のマスク、他は `None` (guest/numaspin.golden の node) @test(sake::guests numaspin::the_default_host_matches_windows) @kani(processor_node_mask)
///
/// 篩型で絞らない: 番号はゲストの値の全て
pub(super) const fn node_mask(node: u16) -> Option<u32> {
    if node == 0 { Some(super::super::affinity::PROCESSORS) } else { None }
}

/// GROUP_AFFINITY のバイト列: マスク (番地の幅)、組 0、予約 3 語の 0。
///
/// # 契約
/// - 後: 32 ビットは 12 バイト、64 ビットは 16 バイトで、先頭がマスク、残りは 0 @kani(processor_group_affinity)
///
/// 篩型で絞らない: マスクはどの値でも (並べるだけ)
pub(super) fn group_affinity(word: Word, mask: u32) -> Vec<u8> {
    let mut bytes = u64::from(mask).to_le_bytes().to_vec();
    let (address, total) = match word {
        Word::Narrow => (4, 12),
        Word::Wide => (8, 16),
    };
    bytes.truncate(address);
    bytes.resize(total, 0);
    bytes
}

/// ゲストの `out` へ `bytes` を書く。書けない出力先は測っていないので `Unsupported`。
fn put(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, out: Va, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), out, bytes).or_unsupported(api, Kernel32Case::UnwritableOut)?;
    Ok(())
}

/// `GetCurrentProcessorNumber` と `FlushProcessWriteBuffers`。処理器の番号は 0 で、sake のスレッドは順に走るので書き込みは
/// 既に全てのスレッドから見える (FlushProcessWriteBuffers は値を返さない)。
///
/// # 契約
/// - 後: 0 を返し、何も変えない (最後のエラーも) @test(sake::guests numaspin::the_default_host_matches_windows)
/// - 変える: なし
const fn zero_without_changes(_ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(0))
}

/// `GetCurrentProcessorNumberEx`: PROCESSOR_NUMBER (組、番号、予約) を書く。
///
/// # 契約
/// - 拒む: 書けない出力先は `Unsupported`
/// - 後: 4 バイトの 0 (組 0 の処理器 0)。最後のエラーは変えない @test(sake::guests numaspin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn current_processor_number_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (out,): (Va,)) -> Result<Reply, End> {
    put(ctx, "GetCurrentProcessorNumberEx", out, &[0; 4])?;
    Ok(Reply::Return(0))
}

/// `GetNumaHighestNodeNumber`。
///
/// # 契約
/// - 拒む: 書けない出力先は `Unsupported`
/// - 後: 0 を書いて TRUE。最後のエラーは変えない (guest/numaspin.golden の highest) @test(sake::guests numaspin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn highest_node_number(ctx: &mut Ctx<'_, '_, Kernel32>, (out,): (Va,)) -> Result<Reply, End> {
    put(ctx, "GetNumaHighestNodeNumber", out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(TRUE))
}

/// `GetNumaNodeProcessorMask(ノード, ULONGLONG の出力先)`。ノードは UCHAR。
///
/// # 契約
/// - 拒む: 書けない出力先は `Unsupported`
/// - 後: ノード 0 はマスクを 64 ビットで書いて TRUE、他は何も書かず FALSE と ERROR_INVALID_PARAMETER @test(sake::guests numaspin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn node_processor_mask(ctx: &mut Ctx<'_, '_, Kernel32>, (node, out): (Number, Va)) -> Result<Reply, End> {
    let [low, ..] = node.0.to_le_bytes();
    let Some(mask) = node_mask(u16::from(low)) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    put(ctx, "GetNumaNodeProcessorMask", out, &u64::from(mask).to_le_bytes())?;
    Ok(Reply::Return(TRUE))
}

/// `GetNumaNodeProcessorMaskEx(ノード, GROUP_AFFINITY の出力先)`。ノードは USHORT。
///
/// # 契約
/// - 拒む: 書けない出力先は `Unsupported`
/// - 後: ノード 0 は [`group_affinity`] を書いて TRUE、他は何も書かず FALSE と ERROR_INVALID_PARAMETER @test(sake::guests numaspin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn node_processor_mask_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (node, out): (Number, Va)) -> Result<Reply, End> {
    let [low, high, ..] = node.0.to_le_bytes();
    let Some(mask) = node_mask(u16::from_le_bytes([low, high])) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    let bytes = group_affinity(needs::word(ctx), mask);
    put(ctx, "GetNumaNodeProcessorMaskEx", out, &bytes)?;
    Ok(Reply::Return(TRUE))
}

/// `IsWow64Process2(プロセスのハンドル, プロセスの機械の出力先, OS の機械の出力先 (NULL 可))`。
///
/// # 契約
/// - 拒む: x64 のプログラムからの呼び出し (測っていない)、[`wow64_target`] の拒むハンドル、書けない出力先は `Unsupported`
/// - 後: 自分のプロセスは i386、NULL のハンドルは 0 を書き、OS の出力先があれば AMD64 を書いて TRUE。最後のエラーは変えない (guest/numaspin.golden の wow2) @test(sake::guests numaspin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn is_wow64_process2(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, machine, native): (Handle, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IsWow64Process2";
    match needs::word(ctx) {
        Word::Narrow => {}
        Word::Wide => return Err(unsupported(API, Kernel32Case::WideWow64Machine)),
    }
    let own = match wow64_target(ctx, API, handle)? {
        Wow64Target::Own => MACHINE_I386,
        Wow64Target::Null => MACHINE_UNKNOWN,
    };
    put(ctx, API, machine, &own.to_le_bytes())?;
    if native.get() != 0 {
        put(ctx, API, native, &MACHINE_AMD64.to_le_bytes())?;
    }
    Ok(Reply::Return(TRUE))
}
