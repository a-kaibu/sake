//! kernel32 の GlobalMemoryStatus。
//!
//! Windows 実機 (guest/krkrboot.golden、CI の windows-2025 の 32 ビットのプロセス) で測った値: 長さは渡した dwLength に
//! 関わらず 32 を書く。物理のメモリの全体は 2 GB を超えるので 0x7FFFFFFF に、頁ファイルの全体は 4 GB を超えるので
//! 0xFFFFFFFF に切り詰めて見せる。仮想の空間は 0x7FFE0000 (0x10000 から 0x7FFEFFFF)。空きは全体を超えず、0 でない。
//! sake の空きの物理と頁ファイルは、切り詰めた全体と同じ (切り詰めの上限より多く空いている機械として見せる)。
//! 使用率はその二つから求めた 0。仮想の空きは、全体から利用者の範囲の確保 (VirtualAlloc・イメージ・スタック・ヒープ)
//! の長さを引いたもの。最後のエラーは変えない。

use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api};
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

/// メモリの状態の関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "GlobalMemoryStatus", global_memory_status),
];

/// 物理のメモリの全体と空き (2 GB の上限で切り詰めた値)。
const PHYSICAL: u32 = 0x7FFF_FFFF;
/// 頁ファイルの全体と空き (4 GB の上限で切り詰めた値)。
const PAGE_FILE: u32 = 0xFFFF_FFFF;
/// 利用者の仮想の空間の大きさ (0x10000 から 0x7FFEFFFF)。
const TOTAL_VIRTUAL: u32 = 0x7FFE_0000;
/// 物理のメモリの使用率 (空きが全体と同じなので 0)。
const LOAD: u32 = 0;
/// MEMORYSTATUS の大きさ。
const LENGTH: u32 = 32;

/// # 契約
/// - 拒む: 書けなければ呼び出し元のスレッドのアクセス違反の返事
/// - 後: MEMORYSTATUS へ長さ 32・使用率 0・物理の全体と空き 0x7FFFFFFF・頁ファイルの全体と空き 0xFFFFFFFF・仮想の全体 0x7FFE0000 と、全体から確保の長さを引いた仮想の空きを書く。最後のエラーは変えない (guest/krkrboot.golden の memory*) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn global_memory_status(ctx: &mut Ctx<'_, '_, Kernel32>, (status,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    let avail_virtual = TOTAL_VIRTUAL.saturating_sub(needs::allocated_bytes(ctx));
    let fields = [LENGTH, LOAD, PHYSICAL, PHYSICAL, PAGE_FILE, PAGE_FILE, TOTAL_VIRTUAL, avail_virtual];
    let mut bytes = [0u8; 32];
    for (slot, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(fields) {
        *slot = value.to_le_bytes();
    }
    Ok(abi::write_bytes(ctx.process(), ctx.env(), Va::new(status), &bytes).or_raise(at)?.err().unwrap_or(Reply::Return(0)))
}
