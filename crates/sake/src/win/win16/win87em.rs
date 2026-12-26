//! WIN87EM: 浮動小数点の模擬の DLL。コプロセッサのある機械なので、x87 の命令はプロセッサがそのまま実行し、ここは
//! C の実行時ライブラリが起動と終了で呼ぶ `__FPMATH` だけを持つ (実機未確認)。
//!
//! `__FPMATH` は引数をスタックでなくレジスタで受ける。BX が仕事の番号。

use sake_cpu::{Flags, Reg};

use super::cases::Win16Case;
use super::gate::{Api16, Call, Call16, Handler16, Reply16};
use super::kernel::set_registers;
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::{Env, Windows};

/// 始める。
const START: u32 = 0;
/// 終える。
const STOP: u32 = 2;
/// 浮動小数点の例外の手続きを置く (例外は全て隠されたままなので呼ぶことは無い)。
const HANDLER: u32 = 3;
/// コプロセッサの有無を AX に問う。
const PRESENT: u32 = 11;

/// WIN87EM の行。
pub(super) static WIN87EM: &[Api16] = &[Api16 { module: "WIN87EM", name: "__FPMATH", params: &[], call: Call::Own(Handler16(fpmath)) }];

/// BX の番号の仕事をする。
///
/// # 契約
/// - 拒む: 持っていない番号なら `End`
/// - 後: 始めるは AX を 0 にしてキャリーを下ろす。終えると手続きを置くは何も変えない。有無の問いは AX が 1 @test(sake::win16 the_floating_point_library_starts_and_answers)
/// - 変える: win
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: レジスタはプログラムが置いたまま (知らない番号は断る)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn fpmath(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let function = win.task(call.thread)?.cpu.cpu.reg(Reg::Ebx) & 0xFFFF;
    match function {
        START => {
            set_registers(win, call.thread, &[(Reg::Eax, 0)])?;
            let cpu = &mut win.task(call.thread)?.cpu.cpu;
            cpu.flags = cpu.flags.with(sake_cpu::Masked { mask: Flags::CF, value: 0 });
        }
        STOP | HANDLER => {}
        PRESENT => set_registers(win, call.thread, &[(Reg::Eax, 1)])?,
        _ => return Err(unsupported("__FPMATH", Win16Case::FloatingPointFunction)),
    }
    Ok(Reply16::Keep)
}
