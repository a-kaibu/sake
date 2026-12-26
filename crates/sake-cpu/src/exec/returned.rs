//! 関数の戻り値を x87 で受け渡す: 単精度の値を ST(0) へ積み、呼んだ手続きの返した ST(0) を取り出す。
//!
//! ゲストの外で処理する関数も、呼び出し規約 (stdcall・cdecl) の通り float を ST(0) で返す。積み方は FLD m32 そのもので、
//! 積む先が空きでない、信号を出す NaN、非正規化数、隠していない例外の全てが命令と同じになるよう、参照実行器の命令を
//! 使う。

use crate::state::Masked;
use super::{Access, Bus, Cause, Exit, MemFault, step_inst};
use crate::inst::x87::{Operand, Real, X87};
use crate::inst::{Atomicity, Inst, MemRef, Op, Seg};
use crate::state::{Cpu, Flags};

/// 番地 0 に 4 バイトの値だけがあるメモリ。
struct Word([u8; 4]);

/// # 契約
/// - 後: 番地 `addr` の、`access` の失敗 (置いていないメモリ) @test(a_returned_float_is_loaded_like_fld)
///
/// 篩型で絞らない: 番地は 32 ビットの全ての値をとる
const fn absent(addr: u32, access: Access) -> MemFault {
    MemFault { addr, access, cause: Cause::NotPresent }
}

impl Bus for Word {
    /// 篩型で絞らない: 切れ端の長さは呼ぶ側が決め、どの長さも受け付ける
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        if addr != 0 || out.len() != self.0.len() {
            return Err(absent(addr, Access::Read));
        }
        out.copy_from_slice(&self.0);
        Ok(())
    }

    /// 篩型で絞らない: 切れ端の長さは呼ぶ側が決め、どの長さも受け付ける
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, _out: &mut [u8]) -> Result<(), MemFault> {
        Err(absent(addr, Access::Execute))
    }

    /// 篩型で絞らない: 切れ端の長さは呼ぶ側が決め、どの長さも受け付ける
    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        if addr != 0 || data.len() != self.0.len() {
            return Err(absent(addr, Access::Write));
        }
        self.0.copy_from_slice(data);
        Ok(())
    }
}

/// 単精度のビット `bits` を、FLD m32 と同じく ST(0) へ積む (float を返す関数の戻り)。
///
/// # 契約
/// - 拒む: 隠していない x87 の例外が待っていれば、FLD と同じ [`Exit::Trap`]
/// - 後: x87 の状態が、`bits` を置いたメモリからの FLD m32 の後と同じ (積む先が空きでなければ不定値と IE・SF・C1)。他のレジスタと EIP は変わらず、一命令ごとのトラップも起こさない @test(a_returned_float_is_loaded_like_fld)
/// - 変える: cpu.fpu
/// - 失敗: 何も変えない @test(a_returned_float_is_loaded_like_fld)
///
/// 篩型で絞らない: 値は生のビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(&mut Cpu, u32) -> Result<(), Exit>)]
pub fn load_single(cpu: &mut Cpu, bits: u32) -> Result<(), Exit> {
    let load = Op::X87(X87::Load(Operand::Real(MemRef::absolute(0), Real::F32)));
    let mut after = *cpu;
    // 一命令ごとのトラップは、戻った後のゲストの命令で起きる。
    after.flags = after.flags.with(Masked { mask: Flags::TF, value: 0 });
    step_inst(&mut after, &mut Word(bits.to_le_bytes()), Inst { len: 2, op: load, atomicity: Atomicity::Plain, seg: Seg::Flat })?;
    cpu.fpu = after.fpu;
    Ok(())
}

/// ST(0) を FSTP m32 と同じく単精度のビットにして取り出す (float を返す手続きの戻りを呼んだ側が受ける)。
///
/// # 契約
/// - 拒む: 隠していない x87 の例外が待っていれば、FSTP と同じ [`Exit::Trap`]
/// - 後: 返す値と x87 の状態が、FSTP m32 の後と同じ (ST(0) が空なら不定値と IE・SF)。他のレジスタと EIP は変わらない @test(a_stored_float_is_popped_like_fstp)
/// - 変える: cpu.fpu
/// - 失敗: 何も変えない @test(a_stored_float_is_popped_like_fstp)
///
/// 篩型で絞らない: 値は生のビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(&mut Cpu) -> Result<u32, Exit>)]
pub fn store_single(cpu: &mut Cpu) -> Result<u32, Exit> {
    let store = Op::X87(X87::Store { dst: Operand::Real(MemRef::absolute(0), Real::F32), pop: true, truncate: false });
    let mut after = *cpu;
    after.flags = after.flags.with(Masked { mask: Flags::TF, value: 0 });
    let mut word = Word([0; 4]);
    step_inst(&mut after, &mut word, Inst { len: 2, op: store, atomicity: Atomicity::Plain, seg: Seg::Flat })?;
    cpu.fpu = after.fpu;
    Ok(u32::from_le_bytes(word.0))
}
