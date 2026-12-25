//! kernel32 の GlobalMemoryStatus と GlobalMemoryStatusEx。
//!
//! Windows 実機 (guest/krkrboot.golden、CI の windows-2025 の 32 ビットのプロセス) で測った値: 長さは渡した dwLength に
//! 関わらず 32 を書く。物理のメモリの全体は 2 GB を超えるので 0x7FFFFFFF に、頁ファイルの全体は 4 GB を超えるので
//! 0xFFFFFFFF に切り詰めて見せる。仮想の空間は 0x7FFE0000 (0x10000 から 0x7FFEFFFF)。空きは全体を超えず、0 でない。
//! sake の空きの物理と頁ファイルは、切り詰めた全体と同じ (切り詰めの上限より多く空いている機械として見せる)。
//! 使用率はその二つから求めた 0。仮想の空きは、全体から利用者の範囲の確保 (VirtualAlloc・イメージ・スタック・ヒープ)
//! の長さを引いたもの。最後のエラーは変えない。
//!
//! GlobalMemoryStatusEx は切り詰めない 64 ビットの量を書く (guest/machinfo.golden)。長さの欄が 64 でなければ何も書かずに
//! ERROR_INVALID_PARAMETER で FALSE。物理と頁ファイルの量はページの倍数で、頁ファイルの全体は物理の全体以上、仮想の
//! 全体と空きは GlobalMemoryStatus と同じ値、拡張の空きは 0。

use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

/// メモリの状態の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GlobalMemoryStatus", global_memory_status),
    api!(Kernel32, "GlobalMemoryStatusEx", global_memory_status_ex),
];

/// 物理のメモリの全体と空き (sake の機械は 8 GiB)。
const PHYSICAL: u64 = 0x2_0000_0000;
/// 頁ファイルの全体と空き (物理の全体を含む)。
const PAGE_FILE: u64 = 0x2_8000_0000;
/// GlobalMemoryStatus の物理の量の上限 (2 GB)。
pub(in crate::win) const PHYSICAL_LIMIT: u32 = 0x7FFF_FFFF;
/// GlobalMemoryStatus の頁ファイルの量の上限 (4 GB)。
const PAGE_FILE_LIMIT: u32 = 0xFFFF_FFFF;
/// 利用者の仮想の空間の大きさ (0x10000 から 0x7FFEFFFF)。
const TOTAL_VIRTUAL: u32 = 0x7FFE_0000;
/// 物理のメモリの使用率 (空きが全体と同じなので 0)。
const LOAD: u32 = 0;
/// MEMORYSTATUS の大きさ。
const LENGTH: u32 = 32;
/// MEMORYSTATUSEX の大きさ。
const LENGTH_EX: u32 = 64;

/// 量 `bytes` を、GlobalMemoryStatus の上限 `limit` で切り詰めた値。
///
/// # 契約
/// - 後: `bytes` と `limit` の小さい方 @kani(memory_status_clamps)
///
/// 篩型で絞らない: 量はどの値でも (上限で切り詰める)
#[flux_rs::spec(fn(u64, u32) -> u32)]
fn clamped(bytes: u64, limit: u32) -> u32 {
    u32::try_from(bytes).map_or(limit, |low| low.min(limit))
}

/// # 契約
/// - 拒む: 書けなければ呼び出し元のスレッドのアクセス違反の返事
/// - 後: MEMORYSTATUS へ長さ 32・使用率 0・物理の全体と空き 0x7FFFFFFF・頁ファイルの全体と空き 0xFFFFFFFF・仮想の全体 0x7FFE0000 と、全体から確保の長さを引いた仮想の空きを書く。最後のエラーは変えない (guest/krkrboot.golden の memory*) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn global_memory_status(ctx: &mut Ctx<'_, '_, Kernel32>, (status,): (u32,)) -> Result<Reply, End> {
    let avail_virtual = TOTAL_VIRTUAL.saturating_sub(needs::allocated_bytes(ctx));
    let physical = clamped(PHYSICAL, PHYSICAL_LIMIT);
    let page_file = clamped(PAGE_FILE, PAGE_FILE_LIMIT);
    let fields = [LENGTH, LOAD, physical, physical, page_file, page_file, TOTAL_VIRTUAL, avail_virtual];
    let mut bytes = [0u8; 32];
    for (slot, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(fields) {
        *slot = value.to_le_bytes();
    }
    Ok(ctx.write_or_raise(Va::new(status), &bytes)?.err().unwrap_or(Reply::Return(0)))
}

/// `GlobalMemoryStatusEx`。
///
/// # 契約
/// - 拒む: 長さの欄を読めないか、書けなければ呼び出し元のスレッドのアクセス違反の返事
/// - 後: 長さの欄が 64 なら、MEMORYSTATUSEX へ使用率 0・物理の全体と空き 8 GiB・頁ファイルの全体と空き 10 GiB・仮想の全体 0x7FFE0000 と GlobalMemoryStatus と同じ空き・拡張の空き 0 を書いて TRUE で、最後のエラーを変えない。他の長さは何も書かずに ERROR_INVALID_PARAMETER で FALSE @test(sake::guests machinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn global_memory_status_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (status,): (Va,)) -> Result<Reply, End> {
    let length = match ctx.read_or_raise::<u32>(status)? {
        Ok(length) => length,
        Err(reply) => return Ok(reply),
    };
    if length != LENGTH_EX {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let avail_virtual = TOTAL_VIRTUAL.saturating_sub(needs::allocated_bytes(ctx));
    let mut bytes = Vec::with_capacity(64);
    bytes.extend_from_slice(&LENGTH_EX.to_le_bytes());
    bytes.extend_from_slice(&LOAD.to_le_bytes());
    for value in [PHYSICAL, PHYSICAL, PAGE_FILE, PAGE_FILE, u64::from(TOTAL_VIRTUAL), u64::from(avail_virtual), 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    Ok(ctx.write_or_raise(status, &bytes)?.err().unwrap_or(Reply::Return(TRUE)))
}

#[cfg(kani)]
mod proofs;
