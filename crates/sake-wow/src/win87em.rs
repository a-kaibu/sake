//! WIN87EM: 浮動小数点の模擬の DLL。コプロセッサのある機械なので、x87 の命令はプロセッサがそのまま実行し、ここは
//! C の実行時ライブラリが起動と終了で呼ぶ `__FPMATH` だけを持つ (実機未確認)。
//!
//! `__FPMATH` は引数をスタックでなくレジスタで受ける。BX が仕事の番号。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::cases::Win16Case;
use sake::win::ctx::Ctx;
use sake::win::win16::Win16;
use sake_cpu::{Flags, Reg};
use sake_win16::far::low_word;

use crate::gate::{Api16, Call, Call16, Handler16, Reply16};
use crate::guest;

/// 始める。
const START: u32 = 0;
/// 終える。
const STOP: u32 = 2;
/// 浮動小数点の例外の手続きを置く (例外は全て隠されたままなので呼ぶことは無い)。
const HANDLER: u32 = 3;
/// コプロセッサの有無を AX に問う。
const PRESENT: u32 = 11;

/// WIN87EM の行。
pub(crate) static WIN87EM: &[Api16] = &[Api16 { module: "WIN87EM", name: "__FPMATH", params: &[], call: Call::Own(Handler16(fpmath)) }];

/// BX の番号の仕事をする。
///
/// # 契約
/// - 拒む: 持っていない番号なら `End`
/// - 後: 始めるは AX を 0 にしてキャリーを下ろす。終えると手続きを置くは何も変えない。有無の問いは AX が 1 @test(sake::win16 the_floating_point_library_starts_and_answers)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn fpmath(ctx: &mut Ctx<'_, '_, Win16>, _: &Call16) -> Result<Reply16, End> {
    let task = guest::task(ctx)?;
    match low_word(task.cpu.cpu.reg(Reg::Ebx)) {
        START => {
            task.set_registers(&[(Reg::Eax, 0)]);
            let cpu = &mut task.cpu.cpu;
            cpu.flags = cpu.flags.with(sake_cpu::Masked { mask: Flags::CF, value: 0 });
        }
        STOP | HANDLER => {}
        PRESENT => task.set_registers(&[(Reg::Eax, 1)]),
        _ => return Err(unsupported("__FPMATH", Win16Case::FloatingPointFunction)),
    }
    Ok(Reply16::Keep)
}
