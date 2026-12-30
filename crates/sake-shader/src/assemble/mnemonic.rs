//! 命令の名前と、名前から決まる動き。

use super::*;

/// 計算の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Operation {
    /// 写す。
    Move,
    /// 足す。
    Add,
    /// 引く。
    Subtract,
    /// 掛ける。
    Multiply,
    /// 色の内積。
    Product,
}

impl Operation {
    /// 命令の語。
    ///
    /// # 契約
    /// - 後: D3DSIO_MOV・ADD・SUB・MUL・DP3 の番号 @test(sake::guests asmps10::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> u32{n: 1 <= n && n <= 8})]
    pub(super) const fn word(self) -> u32 {
        match self {
            Operation::Move => 1,
            Operation::Add => 2,
            Operation::Subtract => 3,
            Operation::Multiply => 5,
            Operation::Product => 8,
        }
    }

    /// 二つめの読み元を取るか。
    ///
    /// # 契約
    /// - 後: `mov` の他は取る @test(sake::guests asmps10::the_default_host_matches_windows)
    pub(super) const fn takes_two(self) -> bool {
        match self {
            Operation::Move => false,
            Operation::Add | Operation::Subtract | Operation::Multiply | Operation::Product => true,
        }
    }
}

/// 命令の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mnemonic {
    /// `def`。
    Define,
    /// `tex`。
    Sample,
    /// 計算の命令。
    Compute(Operation),
}

/// 他のシェーダーの命令の名前 (Direct3D 9 の d3d9types.h の D3DSIO_*)。この版での答えは測っていない。
const OTHER_MNEMONICS: [&str; 69] = [
    "abs", "bem", "break", "breakc", "breakp", "call", "callnz", "cmp", "cnd", "crs", "dcl", "defb", "defi", "dp2add", "dp4", "dst", "dsx", "dsy",
    "else", "endif", "endloop", "endrep", "exp", "expp", "frc", "if", "ifc", "label", "lit", "log", "logp", "loop", "lrp", "m3x2", "m3x3", "m3x4",
    "m4x3", "m4x4", "mad", "max", "min", "mova", "nop", "nrm", "phase", "pow", "rcp", "rep", "ret", "rsq", "setp", "sge", "sgn", "sincos", "slt",
    "texbem", "texbeml", "texcoord", "texcrd", "texdepth", "texdp3", "texdp3tex", "texkill", "texld", "texldb", "texldd", "texldl", "texldp", "texm3x3",
];

/// 命令の名前を読む。
///
/// # 契約
/// - 拒む: 他の版か測っていない命令 (`tex` の仲間を含む) と、命令の名前の形でない語なら `UnmeasuredSource`
/// - 後: 命令。命令でない小文字の語は `None` (文法の誤り) @test(only_measured_mnemonics_answer)
pub(super) fn mnemonic(word: &str) -> Result<Option<Mnemonic>, Refusal> {
    match word {
        "def" => Ok(Some(Mnemonic::Define)),
        "tex" => Ok(Some(Mnemonic::Sample)),
        "mov" => Ok(Some(Mnemonic::Compute(Operation::Move))),
        "add" => Ok(Some(Mnemonic::Compute(Operation::Add))),
        "sub" => Ok(Some(Mnemonic::Compute(Operation::Subtract))),
        "mul" => Ok(Some(Mnemonic::Compute(Operation::Multiply))),
        "dp3" => Ok(Some(Mnemonic::Compute(Operation::Product))),
        _ if OTHER_MNEMONICS.contains(&word) || word.starts_with("tex") || !plain(word) => Err(Refusal::UnmeasuredSource),
        _ => Ok(None),
    }
}

/// 誤りの知らせに出る形を測った語か: 小文字と数字だけの語。
///
/// # 契約
/// - 後: 小文字と数字だけなら真 @test(only_measured_mnemonics_answer)
pub(super) fn plain(word: &str) -> bool {
    word.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
}
