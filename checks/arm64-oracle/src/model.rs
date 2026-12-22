//! モデルのプロセスとの受け渡し (model.c の `struct Input` と `struct Output`)。

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use sake_arm64::exec::{Exit, Trap};
use sake_arm64::fp::{Control, Status};
use sake_arm64::{Nzcv, Size, Vreg, untagged};
use sake_isa::{Access, Addr64, Cause, MemFault};

use crate::cases::{DATA_BYTES, Machine, reg_or_sp};

/// 浮動小数点と SIMD のレジスタのバイト数。
const VECTORS: usize = 32 * 16;
/// 整数の状態の 64 ビットの数: X0 から X30、SP、PC、TPIDR_EL0、TPIDRRO_EL0。
const WORDS: usize = 35;
/// 答えのバイト数。
const OUTPUT: usize = 24 + WORDS * 8 + VECTORS + 16 + DATA_BYTES;

/// モデルが答えなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silent {
    /// 実装が決めるとされる所で、モデルが例外も取らずに止まった。
    Unspecified,
    /// モデルの中の表明が破れてプロセスが終わった。
    Died,
}

/// 動いているモデル。
pub struct Model {
    child: Child,
    input: ChildStdin,
    output: ChildStdout,
}

impl Model {
    /// モデルを起こす。
    pub fn spawn(path: &Path) -> Model {
        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|error| panic!("{} を起こせない ({error})。先に build.sh を走らせる", path.display()));
        let input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        Model { child, input, output }
    }

    /// 一つの命令を実行した終わり。`Died` なら、モデルを起こし直す。
    pub fn step(&mut self, start: &Machine) -> Result<(Machine, Result<(), Exit>), Silent> {
        let mut bytes = Vec::with_capacity(OUTPUT);
        bytes.extend_from_slice(&u64::from(start.word).to_le_bytes());
        for number in 0..32 {
            bytes.extend_from_slice(&start.cpu.get(reg_or_sp(number)).to_le_bytes());
        }
        for value in [start.cpu.pc, start.cpu.tpidr, start.cpu.tpidrro] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        for number in 0..32 {
            bytes.extend_from_slice(&start.cpu.vector(Vreg::new(number)).to_le_bytes());
        }
        for value in [start.cpu.nzcv.register() >> 28, start.cpu.control.register(), start.cpu.status.register(), 0] {
            bytes.extend_from_slice(&u32::try_from(value).unwrap().to_le_bytes());
        }
        bytes.extend_from_slice(&start.data);
        let mut answer = vec![0; OUTPUT];
        if self.input.write_all(&bytes).and_then(|()| self.input.flush()).and_then(|()| self.output.read_exact(&mut answer)).is_err() {
            return Err(Silent::Died);
        }
        read(start, &answer)
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        // 既に止まっていれば、止める相手がいないだけである。
        if self.child.kill().is_ok() {
            self.child.wait().unwrap();
        }
    }
}

/// 答えを読む。
fn read(start: &Machine, answer: &[u8]) -> Result<(Machine, Result<(), Exit>), Silent> {
    let word = |at: usize| u64::from_le_bytes(answer[at * 8..at * 8 + 8].try_into().unwrap());
    let (kind, esr, far) = (word(0), word(1), word(2));
    let mut end = start.clone();
    for number in 0..32 {
        end.cpu.set(reg_or_sp(number), Size::X, word(3 + usize::try_from(number).unwrap()));
    }
    (end.cpu.pc, end.cpu.tpidr, end.cpu.tpidrro) = (word(35), word(36), word(37));
    let flags = |at: usize| u32::from_le_bytes(answer[(3 + WORDS) * 8 + VECTORS + at * 4..][..4].try_into().unwrap());
    end.cpu.nzcv = Nzcv::from_bits(flags(0));
    end.cpu.control = Control::from_register(u64::from(flags(1)));
    end.cpu.status = Status::from_register(u64::from(flags(2)));
    let exit = match kind {
        0 => Ok(()),
        1 => Err(exception(start.word, esr, far)),
        _ => return Err(Silent::Unspecified),
    };
    // システムレジスタの読み書きが拒まれたとき、モデルは転送の途中の値を Rt に残す。例外を取った命令はレジスタを
    // 変えないのが仕様である。
    if start.word >> 24 == 0xD5 && matches!(exit, Err(Exit::Trap(Trap::Undefined(_)))) {
        let pc = end.cpu.pc;
        end.cpu = start.cpu;
        end.cpu.pc = pc;
    }
    // 途中で失敗した読み書きがどこまで進んだかを、仕様は決めない。sake は何も変えない。
    if !matches!(exit, Err(Exit::Fault(_))) {
        let vectors = &answer[(3 + WORDS) * 8..][..VECTORS];
        for (number, value) in (0..).zip(vectors.as_chunks::<16>().0) {
            end.cpu.set_vector(Vreg::new(number), u128::from_le_bytes(*value));
        }
        end.data.copy_from_slice(&answer[OUTPUT - DATA_BYTES..]);
    }
    Ok((end, exit))
}

/// 例外の理由 (ESR_EL1) と番地 (FAR_EL1) を、参照実行器の止まる理由にする。
fn exception(word: u32, esr: u64, far: u64) -> Exit {
    let number = u16::try_from(esr & 0xFFFF).unwrap();
    // FAR_EL1 には札が残る。参照実行器は、札を除いた番地を報告する。
    let (raw, at) = (Addr64::new(far), Addr64::new(untagged(far)));
    match esr >> 26 {
        // 未定義、EL0 に許していないシステムレジスタ、SVE と SME の群。
        0x00 | 0x18 | 0x19 | 0x1D => Exit::Trap(Trap::Undefined(word)),
        0x15 => Exit::SupervisorCall(number),
        0x3C => Exit::Trap(Trap::Breakpoint(number)),
        0x22 => Exit::Trap(Trap::PcAlignment),
        0x26 => Exit::Trap(Trap::StackAlignment),
        class @ (0x20 | 0x24) => {
            // キャッシュの操作 (CM) では、書き込みのビット (WnR) はいつも 1 で、意味が無い。
            let access = if class == 0x20 {
                Access::Execute
            } else if esr & 0x40 != 0 && esr & 0x100 == 0 {
                Access::Write
            } else {
                Access::Read
            };
            match esr & 0x3F {
                0b00_0100..=0b00_0111 => Exit::Fault(MemFault { addr: at, access, cause: Cause::NotPresent }),
                0b00_1100..=0b00_1111 => Exit::Fault(MemFault { addr: at, access, cause: Cause::Protection }),
                0b10_0001 => Exit::Trap(Trap::DataAlignment(raw)),
                other => panic!("{word:08x}: 知らない失敗の番号 {other:#x}"),
            }
        }
        other => panic!("{word:08x}: 知らない例外の種類 {other:#x}"),
    }
}
