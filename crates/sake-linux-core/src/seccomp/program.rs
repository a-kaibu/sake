//! 濾過の命令の列。確かめを通った列だけが [`Program`] になり、動かすときに失敗の無い形を持つ。

use super::data::BYTES;

/// 一つの濾過の命令の数の上限 (BPF_MAXINSNS)。
pub const MOST_INSTRUCTIONS: usize = 4096;

/// ゲストの `struct sock_filter`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instruction {
    /// 命令。
    pub code: u16,
    /// 成り立つときに飛ばす命令の数。
    pub taken: u8,
    /// 成り立たないときに飛ばす命令の数。
    pub other: u8,
    /// 値。
    pub value: u32,
}

/// 値を入れる先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Register {
    /// A。
    Accumulator,
    /// X。
    Index,
}

/// 二つ目の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    /// 命令の値。
    Constant(u32),
    /// X。
    Index,
}

/// 二つの値の計算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Arithmetic {
    Add,
    Subtract,
    Multiply,
    Divide,
    And,
    Or,
    Xor,
    ShiftLeft,
    ShiftRight,
}

/// 飛ぶかの比べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Test {
    Equal,
    Greater,
    GreaterOrEqual,
    AnyBit,
}

/// 16 個の作業用の語の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cell(u8);

impl Cell {
    /// `value` 番目の語。16 より前でなければ `None`。
    fn new(value: u32) -> Option<Cell> {
        u8::try_from(value).ok().filter(|at| *at < 16).map(Cell)
    }

    /// 並びの中の位置。
    pub(super) fn at(self) -> usize {
        usize::from(self.0)
    }

    /// 16 個の印の中の、この語のビット。
    const fn bit(self) -> u16 {
        1u16.wrapping_shl(u32::from_le_bytes([self.0, 0, 0, 0]))
    }
}

/// 確かめを通った命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Operation {
    /// `struct seccomp_data` の語を A に読む。
    Data(u8),
    Constant(Register, u32),
    Load(Register, Cell),
    Store(Register, Cell),
    Calculate(Arithmetic, Source),
    Negate,
    /// A を X へ。
    ToIndex,
    /// X を A へ。
    FromIndex,
    Skip(u32),
    Branch { test: Test, with: Source, taken: u8, other: u8 },
    Return(Source),
    ReturnAccumulator,
}

/// 確かめを通った濾過。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    operations: Vec<Operation>,
}

/// 命令一つを読む。`SECCOMP` で使えない命令か、値がおかしければ `None`。
fn decode(instruction: Instruction) -> Option<Operation> {
    let Instruction { code, taken, other, value } = instruction;
    let constant = Source::Constant(value);
    let calculate = |with: Arithmetic, source: Source| {
        let refused = match (with, source) {
            (Arithmetic::Divide, Source::Constant(0)) => true,
            (Arithmetic::ShiftLeft | Arithmetic::ShiftRight, Source::Constant(by)) => by >= 32,
            _ => false,
        };
        (!refused).then_some(Operation::Calculate(with, source))
    };
    let branch = |test: Test, with: Source| Some(Operation::Branch { test, with, taken, other });
    match code {
        // BPF_LD | BPF_W | BPF_ABS。4 の倍数の、構造の中の位置だけ。
        0x20 => {
            let word = u8::try_from(value / 4).ok()?;
            (value < BYTES && value % 4 == 0).then_some(Operation::Data(word))
        }
        // BPF_LD・BPF_LDX の BPF_LEN は、構造の長さを読む。
        0x80 => Some(Operation::Constant(Register::Accumulator, BYTES)),
        0x81 => Some(Operation::Constant(Register::Index, BYTES)),
        0x00 => Some(Operation::Constant(Register::Accumulator, value)),
        0x01 => Some(Operation::Constant(Register::Index, value)),
        0x60 => Cell::new(value).map(|cell| Operation::Load(Register::Accumulator, cell)),
        0x61 => Cell::new(value).map(|cell| Operation::Load(Register::Index, cell)),
        0x02 => Cell::new(value).map(|cell| Operation::Store(Register::Accumulator, cell)),
        0x03 => Cell::new(value).map(|cell| Operation::Store(Register::Index, cell)),
        0x04 => calculate(Arithmetic::Add, constant),
        0x0c => calculate(Arithmetic::Add, Source::Index),
        0x14 => calculate(Arithmetic::Subtract, constant),
        0x1c => calculate(Arithmetic::Subtract, Source::Index),
        0x24 => calculate(Arithmetic::Multiply, constant),
        0x2c => calculate(Arithmetic::Multiply, Source::Index),
        0x34 => calculate(Arithmetic::Divide, constant),
        0x3c => calculate(Arithmetic::Divide, Source::Index),
        0x44 => calculate(Arithmetic::Or, constant),
        0x4c => calculate(Arithmetic::Or, Source::Index),
        0x54 => calculate(Arithmetic::And, constant),
        0x5c => calculate(Arithmetic::And, Source::Index),
        0x64 => calculate(Arithmetic::ShiftLeft, constant),
        0x6c => calculate(Arithmetic::ShiftLeft, Source::Index),
        0x74 => calculate(Arithmetic::ShiftRight, constant),
        0x7c => calculate(Arithmetic::ShiftRight, Source::Index),
        0xa4 => calculate(Arithmetic::Xor, constant),
        0xac => calculate(Arithmetic::Xor, Source::Index),
        0x84 => Some(Operation::Negate),
        0x07 => Some(Operation::ToIndex),
        0x87 => Some(Operation::FromIndex),
        0x05 => Some(Operation::Skip(value)),
        0x15 => branch(Test::Equal, constant),
        0x1d => branch(Test::Equal, Source::Index),
        0x25 => branch(Test::Greater, constant),
        0x2d => branch(Test::Greater, Source::Index),
        0x35 => branch(Test::GreaterOrEqual, constant),
        0x3d => branch(Test::GreaterOrEqual, Source::Index),
        0x45 => branch(Test::AnyBit, constant),
        0x4d => branch(Test::AnyBit, Source::Index),
        0x06 => Some(Operation::Return(constant)),
        0x16 => Some(Operation::ReturnAccumulator),
        _ => None,
    }
}

/// `at` の命令の後、`skip` 個を飛ばした先が、`length` 個の並びの中か。
fn lands(at: usize, skip: u32, length: usize) -> Option<usize> {
    let next = at.checked_add(1)?.checked_add(usize::try_from(skip).ok()?)?;
    (next < length).then_some(next)
}

/// 飛び先が並びの中で、読む作業用の語はどの道でも先に書いてあるか (`check_load_and_stores`)。
fn sound(operations: &[Operation]) -> bool {
    let length = operations.len();
    // (飛び先ごとの、そこへ着くどの道でも書いてある語)
    let mut arriving = vec![u16::MAX; length];
    let mut written: u16 = 0;
    for (at, operation) in operations.iter().enumerate() {
        let Some(mask) = arriving.get(at) else { return false };
        written &= *mask;
        let targets = match *operation {
            Operation::Store(_, cell) => {
                written |= cell.bit();
                continue;
            }
            Operation::Load(_, cell) => {
                if written & cell.bit() == 0 {
                    return false;
                }
                continue;
            }
            Operation::Skip(skip) => [skip, skip],
            Operation::Branch { taken, other, .. } => [u32::from(taken), u32::from(other)],
            Operation::Data(_)
            | Operation::Constant(..)
            | Operation::Calculate(..)
            | Operation::Negate
            | Operation::ToIndex
            | Operation::FromIndex
            | Operation::Return(_)
            | Operation::ReturnAccumulator => continue,
        };
        for skip in targets {
            let Some(there) = lands(at, skip, length).and_then(|next| arriving.get_mut(next)) else { return false };
            *there &= written;
        }
        written = u16::MAX;
    }
    matches!(operations.last(), Some(Operation::Return(_) | Operation::ReturnAccumulator))
}

impl Program {
    /// 命令の列を確かめる (`bpf_check_classic` と `seccomp_check_filter` の両方を通る列)。
    ///
    /// # 契約
    /// - 拒む: 空か長すぎる列、seccomp で使えない命令、0 で割る定数、32 以上の定数のずらし、並びの外の飛び先と作業用の語、
    ///   書く前に読む語、最後が戻る命令でない列は `None` (Linux は EINVAL)
    /// - 後: [`Program::answer`] が必ず戻る命令で終わる列 @test(sake-linux-core seccomp::tests::checked_programs_always_return) @test(seccomp_behaves_like_linux)
    #[must_use]
    pub fn check(instructions: &[Instruction]) -> Option<Program> {
        if instructions.is_empty() || instructions.len() > MOST_INSTRUCTIONS {
            return None;
        }
        let operations = instructions.iter().map(|instruction| decode(*instruction)).collect::<Option<Vec<_>>>()?;
        sound(&operations).then_some(Program { operations })
    }

    /// 命令の数。
    #[must_use]
    pub const fn length(&self) -> usize {
        self.operations.len()
    }

    /// 確かめを通った命令。
    pub(super) fn operations(&self) -> &[Operation] {
        &self.operations
    }
}
