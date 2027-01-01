//! CFI の命令を番地まで進め、できた行の規則をレジスタに当てる。式の規則は x86-64 の Mach-O の表に現れないので断る。

use crate::dwarf::Described;
use crate::reader::Reader;
use crate::{Malformed, RSP, Registers};

/// 規則を持つ番号の数 (汎用の 16 と戻り番地)。
const COLUMNS: usize = 17;
/// `remember_state` の深さの上限。
const DEPTH: usize = 64;

/// 一つの枠を戻った結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stepped {
    /// 呼んだ側のレジスタ。
    pub caller: Registers,
    /// その枠の番地で積んである呼び出しの引数の大きさ (`DW_CFA_GNU_args_size`)。着地へ移るとき rsp に足す。
    pub arguments: u64,
}

/// 一つのレジスタの戻し方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Rule {
    /// 呼んだ側と同じ。
    #[default]
    Same,
    /// 値は無い (戻り番地なら積み重ねの始まり)。
    Undefined,
    /// CFA からの位置の語。
    At(i64),
    /// CFA に足した値。
    Is(i64),
    /// 別のレジスタの値。
    In(u64),
}

#[derive(Clone, Copy, Debug, Default)]
struct Row {
    /// CFA を求めるレジスタと足す値。
    register: u64,
    offset: i64,
    rules: [Rule; COLUMNS],
    arguments: u64,
}

impl Row {
    fn set(&mut self, register: u64, rule: Rule) {
        // (x86-64 の汎用でないレジスタは呼んだ側に返さない)
        if let Some(column) = usize::try_from(register).ok().and_then(|at| self.rules.get_mut(at)) {
            *column = rule;
        }
    }

    fn restore(&mut self, register: u64, initial: &Row) {
        let rule = usize::try_from(register).ok().and_then(|at| initial.rules.get(at).copied());
        if let Some(rule) = rule {
            self.set(register, rule);
        }
    }
}

struct Machine {
    row: Row,
    initial: Row,
    saved: Vec<Row>,
    /// 行の番地。
    location: u64,
    code_factor: u64,
    data_factor: i64,
}

impl Machine {
    const fn factored(&self, value: i64) -> i64 {
        value.wrapping_mul(self.data_factor)
    }

    const fn advance(&mut self, delta: u64) {
        self.location = self.location.wrapping_add(delta.wrapping_mul(self.code_factor));
    }

    /// 番地 `pc` の行ができるまで `program` の命令を行う。
    fn run(&mut self, mut program: Reader<'_>, end: usize, pc: u64) -> Result<(), Malformed> {
        let signed = |value: u64| i64::try_from(value).map_err(|_| Malformed);
        while program.position() < end && self.location <= pc {
            let code = program.byte()?;
            let low = u64::from(code & 0x3F);
            match code & 0xC0 {
                0x40 => self.advance(low),
                0x80 => {
                    let offset = self.factored(signed(program.unsigned()?)?);
                    self.row.set(low, Rule::At(offset));
                }
                0xC0 => self.row.restore(low, &self.initial),
                _ => match code {
                    0x00 => {}
                    0x02 => self.advance(program.byte()?.into()),
                    0x03 => self.advance(u16::from_le_bytes(program.bytes()?).into()),
                    0x04 => self.advance(u32::from_le_bytes(program.bytes()?).into()),
                    0x05 | 0x14 | 0x2F => {
                        let register = program.unsigned()?;
                        let offset = self.factored(signed(program.unsigned()?)?);
                        let rule = match code {
                            0x05 => Rule::At(offset),
                            0x14 => Rule::Is(offset),
                            _ => Rule::At(offset.wrapping_neg()),
                        };
                        self.row.set(register, rule);
                    }
                    0x06 => {
                        let register = program.unsigned()?;
                        self.row.restore(register, &self.initial);
                    }
                    0x07 => self.row.set(program.unsigned()?, Rule::Undefined),
                    0x08 => self.row.set(program.unsigned()?, Rule::Same),
                    0x09 => {
                        let register = program.unsigned()?;
                        let other = program.unsigned()?;
                        self.row.set(register, Rule::In(other));
                    }
                    0x0A if self.saved.len() < DEPTH => self.saved.push(self.row),
                    0x0B => {
                        // (CFA の規則も覚えた行のものに戻る)
                        self.row = self.saved.pop().ok_or(Malformed)?;
                    }
                    0x0C => {
                        self.row.register = program.unsigned()?;
                        self.row.offset = signed(program.unsigned()?)?;
                    }
                    0x0D => self.row.register = program.unsigned()?,
                    0x0E => self.row.offset = signed(program.unsigned()?)?,
                    0x11 | 0x15 => {
                        let register = program.unsigned()?;
                        let offset = self.factored(program.signed()?);
                        self.row.set(register, if code == 0x11 { Rule::At(offset) } else { Rule::Is(offset) });
                    }
                    0x12 => {
                        self.row.register = program.unsigned()?;
                        self.row.offset = self.factored(program.signed()?);
                    }
                    0x13 => self.row.offset = self.factored(program.signed()?),
                    0x2E => self.row.arguments = program.unsigned()?,
                    _ => return Err(Malformed),
                },
            }
        }
        Ok(())
    }
}

impl Described<'_> {
    /// `pc` に居るフレーム `registers` の、呼んだ側のレジスタ。`read` はゲストの番地の 8 バイトを読む。
    ///
    /// # 契約
    /// - 拒む: 扱わない命令と読めない番地は `None`
    /// - 後: 保存したレジスタ・rsp (CFA)・命令の番地が呼んだ側のもの。戻り番地の規則が無ければ命令の番地は 0
    ///   @test(a_described_function_is_unwound) @test(instructions_give_the_rows_they_describe)
    pub fn stepped<R: FnMut(u64) -> Option<u64>>(&self, pc: u64, registers: &Registers, mut read: R) -> Option<Stepped> {
        let common = &self.common;
        let mut machine = Machine { row: Row::default(), initial: Row::default(), saved: Vec::new(), location: 0, code_factor: common.code_factor, data_factor: common.data_factor };
        machine.run(common.instructions, common.end, 0).ok()?;
        machine.initial = machine.row;
        machine.location = self.start();
        machine.run(self.instructions, self.end, pc).ok()?;
        let row = machine.row;
        let value = |register: u64| usize::try_from(register).ok().map(|at| registers.get(at));
        let frame = value(row.register)?.wrapping_add_signed(row.offset);
        let mut caller = *registers;
        caller.set(RSP, frame);
        caller.ip = 0;
        for (column, rule) in row.rules.iter().enumerate() {
            let found = match *rule {
                Rule::Same | Rule::Undefined => continue,
                Rule::At(offset) => read(frame.wrapping_add_signed(offset))?,
                Rule::Is(offset) => frame.wrapping_add_signed(offset),
                Rule::In(other) => value(other)?,
            };
            if u64::try_from(column) == Ok(common.return_register) {
                caller.ip = found;
            } else {
                caller.set(column, found);
            }
        }
        Some(Stepped { caller, arguments: row.arguments })
    }
}

#[cfg(test)]
mod tests;
