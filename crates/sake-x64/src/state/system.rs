//! システムの命令を、OS が値を決めた後に終える。

use sake_cpu::Flags;
use sake_num::{Absent, OrAbsent as _};

use super::{Cpu, Reg, RegRef, Width};
use crate::inst::{DescriptorQuery, SystemRegister, TableRegister, Trap};

/// 書く値の元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stored {
    /// 表のレジスタ (10 バイト)。
    Table(TableRegister),
    /// システムのレジスタ。
    Register(SystemRegister),
}

impl Stored {
    /// Linux が利用者のプロセスに見せる値。UMIP のある CPU で #GP になった命令を Linux が肩代わりする値 (表の限界は 0、
    /// 基底は固定の番地)。
    ///
    /// # 契約
    /// - 後: GDTR の基底 0xFFFF_FFFF_FFFE_0000、IDTR の基底 0xFFFF_FFFF_FFFF_0000、LDTR は 0、TR は 0x40、CR0 は 0x80050033 @test(linux_answers_system_instructions) @test(random_instructions_match_the_cpu)
    #[must_use]
    pub const fn linux_value(self) -> u128 {
        match self {
            Stored::Table(TableRegister::Global) => 0xFFFF_FFFF_FFFE_0000 << 16,
            Stored::Table(TableRegister::Interrupt) => 0xFFFF_FFFF_FFFF_0000 << 16,
            Stored::Register(SystemRegister::LocalTable) => 0,
            Stored::Register(SystemRegister::Task) => 0x40,
            Stored::Register(SystemRegister::MachineStatus) => 0x8005_0033,
        }
    }

    /// メモリへ書くバイト数。
    ///
    /// # 契約
    /// - 後: 表のレジスタは 10、他は 2 @test(linux_answers_system_instructions)
    #[must_use]
    const fn memory_bytes(self) -> u8 {
        match self {
            Stored::Table(_) => 10,
            Stored::Register(_) => 2,
        }
    }
}

/// 書く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoreTo {
    /// 正準かを確かめる前の番地。
    Memory(u64),
    /// レジスタの下の部分。
    Register(Reg, Width),
}

/// 終えていない SGDT・SIDT・SLDT・STR・SMSW。作れるのは参照実行器だけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemStore {
    pub(crate) what: Stored,
    pub(crate) to: StoreTo,
    pub(crate) next: u64,
}

impl SystemStore {
    /// 書く値の元。
    ///
    /// # 契約
    /// - 後: 命令の読むレジスタ @test(sake-x64::system contract::system_instructions_stop_before_the_instruction_and_are_finished_outside)
    #[must_use]
    pub const fn what(self) -> Stored {
        self.what
    }

    /// メモリへ書く命令の、書く番地 (正準かは確かめていない) とバイト数。値の下からその数を書く。
    ///
    /// # 契約
    /// - 後: メモリへ書く命令なら番地と、表のレジスタは 10、他は 2。レジスタへ書く命令は `None` @test(sake-x64::system contract::system_instructions_stop_before_the_instruction_and_are_finished_outside)
    #[must_use]
    pub const fn memory(self) -> Option<(u64, u8)> {
        match self.to {
            StoreTo::Memory(at) => Some((at, self.what.memory_bytes())),
            StoreTo::Register(..) => None,
        }
    }
}

impl SystemStore {
    /// Linux が肩代わりせず、#GP のまま返すか。カーネルは番地の計算の失敗を -1 で表すので、書く番地がちょうど -1 の命令も
    /// 失敗とみなす。
    ///
    /// # 契約
    /// - 後: メモリへ書く番地が `u64::MAX` なら `true` @test(sake-x64::system contract::system_instructions_stop_before_the_instruction_and_are_finished_outside) @test(random_instructions_match_the_cpu)
    #[must_use]
    pub const fn refused_by_linux(self) -> bool {
        matches!(self.to, StoreTo::Memory(u64::MAX))
    }
}

/// 終えていない LAR・LSL・VERR・VERW。作れるのは参照実行器だけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DescriptorRequest {
    pub(crate) query: DescriptorQuery,
    pub(crate) selector: u16,
    pub(crate) dst: RegRef,
    pub(crate) width: Width,
    pub(crate) next: u64,
}

impl DescriptorRequest {
    /// 調べること。
    ///
    /// # 契約
    /// - 後: 命令の調べること @test(sake-x64::system contract::system_instructions_stop_before_the_instruction_and_are_finished_outside)
    #[must_use]
    pub const fn query(self) -> DescriptorQuery {
        self.query
    }

    /// 調べるセレクタ。
    ///
    /// # 契約
    /// - 後: 読んだセレクタ @test(sake-x64::system contract::system_instructions_stop_before_the_instruction_and_are_finished_outside)
    #[must_use]
    pub const fn selector(self) -> u16 {
        self.selector
    }

    /// 64 ビットの Linux の記述子の表の答え。利用者が触れる記述子は、32 ビットのコード (4)、データ (5)、64 ビットのコード
    /// (6)、CPU の番号を限界に持つ読むだけのデータ (15。CPU は一つなので限界は 0) で、他は許さない。
    ///
    /// # 契約
    /// - 後: 表の利用者の記述子なら、LAR はアクセス権、LSL は限界、VERR は 0、VERW はデータ (5) だけ 0。他は `None` @test(linux_answers_system_instructions) @test(random_instructions_match_the_cpu)
    #[must_use]
    pub const fn linux_answer(self) -> Option<u32> {
        if self.selector & 4 != 0 {
            return None;
        }
        let (access, limit, writable) = match self.selector >> 3 {
            4 => (0x00CF_FB00, u32::MAX, false),
            5 => (0x00CF_F300, u32::MAX, true),
            6 => (0x00AF_FB00, u32::MAX, false),
            15 => (0x0040_F500, 0, false),
            _ => return None,
        };
        match self.query {
            DescriptorQuery::Access => Some(access),
            DescriptorQuery::Limit => Some(limit),
            DescriptorQuery::Readable => Some(0),
            DescriptorQuery::Writable => {
                if writable {
                    Some(0)
                } else {
                    None
                }
            }
        }
    }
}

impl Cpu {
    /// 値 `value` をレジスタへ書いて命令を終える。下の幅の分だけを書き、上は残す (32 ビットでも。Linux の肩代わりは pt_regs へ
    /// その幅だけを写す)。メモリへ書く命令は、呼ぶ側が [`SystemStore::memory`] の範囲へ書いてから呼ぶ。Linux が肩代わりした
    /// 命令の後は、TF が立っていても一命令ごとのトラップは起きない。
    ///
    /// # 契約
    /// - 前: `store` はこの状態の今の RIP で止まった命令で、メモリへ書く命令なら書き終えている @caller
    /// - 後: レジスタへ書く命令なら値を書き、RIP を命令の後にする @test(sake-x64::system contract::system_instructions_stop_before_the_instruction_and_are_finished_outside) @test(random_instructions_match_the_cpu)
    pub fn finish_system_store(&mut self, store: SystemStore, value: u128) {
        if let StoreTo::Register(reg, width) = store.to {
            let keep = u64::MAX.checked_shl(u32::from(width.bytes()).wrapping_mul(8)).absent(Absent::OutOfRange, 0);
            let [b0, b1, b2, b3, b4, b5, b6, b7, ..] = value.to_le_bytes();
            let low = u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7]);
            self.set_reg(reg, self.reg(reg) & keep | low & !keep);
        }
        self.rip = store.next;
    }

    /// 記述子を調べた答え `answer` (許さなければ `None`) で命令を終える。命令の後に起きるトラップがあれば返す。
    ///
    /// # 契約
    /// - 前: `request` はこの状態の今の RIP で止まった命令 @caller
    /// - 拒む: 命令の後のトラップが無ければ `None`
    /// - 後: 許せば ZF を立て、LAR は値の下の部分 (16 ビットなら 0xFF00 のビット)、LSL は限界を書く。許さなければ ZF を下げて何も書かない @test(sake-x64::system contract::system_instructions_stop_before_the_instruction_and_are_finished_outside) @test(random_instructions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, DescriptorRequest, Option<u32>) -> Option<Trap>)]
    pub fn finish_descriptor_query(&mut self, request: DescriptorRequest, answer: Option<u32>) -> Option<Trap> {
        self.flags = self.flags.with(sake_cpu::Masked { mask: Flags::ZF, value: if answer.is_some() { Flags::ZF } else { 0 } });
        if let Some(value) = answer {
            match request.query {
                DescriptorQuery::Access if request.width == Width::W16 => self.set_part(request.width, request.dst, u64::from(value & 0xFF00)),
                DescriptorQuery::Access | DescriptorQuery::Limit => self.set_part(request.width, request.dst, u64::from(value)),
                DescriptorQuery::Readable | DescriptorQuery::Writable => {}
            }
        }
        self.rip = request.next;
        self.flags.any(Flags::TF).then_some(Trap::SingleStep)
    }
}
