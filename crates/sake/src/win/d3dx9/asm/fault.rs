//! 組み立ての誤りと、その知らせの文 (guest/asmps10.golden)。

use core::fmt::{Display, Formatter, Result};

use super::operand::{Channels, Register};

/// 誤り。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Fault {
    /// 文法に合わない語。
    UnexpectedToken(String),
    /// 命令の途中の文の終わり。
    UnexpectedEnd,
    /// 版の無い文。
    VersionExpected,
    /// 数の範囲の外の登録。
    InvalidRegister(String),
    /// 測った選び方でない、一つめの読み元の青。
    BlueSelector,
    /// 一つめの読み元の許されない並び。
    SourceSwizzle,
    /// 書いていない印の読み。
    Uninitialized {
        /// 読んだ登録。
        register: Register,
        /// 書いていない印。
        missing: Channels,
    },
    /// 書けない種類の書き先。
    DestinationBank,
    /// 許されない書き込みの印。
    DestinationMask,
    /// 二度宣言したテクスチャ。
    TextureTwice(Register),
    /// 番号の順でないテクスチャの宣言。
    TextureOrder,
    /// 計算の命令の後のテクスチャの命令。
    TextureLate,
    /// 他の命令の後の定数の宣言。
    ConstantLate,
    /// dp3 に許されない書き込みの印。
    ProductMask,
    /// 多すぎる計算の命令。
    TooManyArithmetic(u32),
    /// 出力 r0 の書いていない印。
    OutputMissing(Channels),
    /// 二度宣言した定数。
    ConstantTwice(Register),
}

/// 印の並び。書いていないものに `*` を付ける。
struct Missing(Channels);

impl Display for Missing {
    /// ` component(*)` か ` components(*)` の後の、四つの印の並び。
    ///
    /// # 契約
    /// - 後: `missing` が一つなら単数、他は複数の名前と、赤から順に `r/0` の形で、`missing` の印に `*` を付けた並び @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: out
    fn fmt(&self, out: &mut Formatter<'_>) -> Result {
        let Missing(Channels(missing)) = self;
        out.write_str(if missing.is_power_of_two() { "component(*)" } else { "components(*)" })
    }
}

/// 印の並びの文 (`*r/0 *g/1 *b/2 a/3`)。
///
/// # 契約
/// - 後: 赤から順に空白で並べ、`missing` の印に `*` を付けた文 @test(sake::guests asmps10::the_default_host_matches_windows)
fn listed(missing: Channels) -> String {
    let marks = [("r/0", 1), ("g/1", 2), ("b/2", 4), ("a/3", 8)];
    marks.map(|(name, bit)| if missing.0 & bit == 0 { name.to_owned() } else { format!("*{name}") }).join(" ")
}

impl Display for Fault {
    /// 番号と文 (`error X2001: ...`)。
    ///
    /// # 契約
    /// - 後: Windows と同じ番号と文 @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: out
    fn fmt(&self, out: &mut Formatter<'_>) -> Result {
        match self {
            Fault::UnexpectedToken(token) => write!(out, "error X2000: syntax error : unexpected token '{token}'"),
            Fault::UnexpectedEnd => out.write_str("error X2000: syntax error : unexpected end of file"),
            Fault::VersionExpected => out.write_str("error X2001: shader version expected"),
            Fault::InvalidRegister(name) => write!(out, "error X2005: invalid register '{name}'"),
            Fault::BlueSelector => out.write_str("error X5026: Src selector .b (first source param) is only valid for instructions that occur in the alpha pipe."),
            Fault::SourceSwizzle => out.write_str("error X5027: Invalid src swizzle for first source param."),
            Fault::Uninitialized { register, missing } => write!(out, "error X5036: Read of uninitialized {} in {register}: {}", Missing(*missing), listed(*missing)),
            Fault::DestinationBank => out.write_str("error X5037: Invalid reg type for dest param."),
            Fault::DestinationMask => out.write_str("error X5046: Dest write mask must be .rgb, .a, or .rgba (all)."),
            Fault::TextureTwice(register) => write!(out, "error X5053: Tex register {register} already declared."),
            Fault::TextureOrder => out.write_str("error X5054: t# registers must appear in sequence (i.e. t0 before t2 OK, but t1 before t0 not valid)."),
            Fault::TextureLate => out.write_str("error X5055: Cannot use tex* instruction after non-tex* instruction."),
            Fault::ConstantLate => out.write_str("error X5063: Const declaration (def) must appear before other instructions."),
            Fault::ProductMask => out.write_str("error X5066: Dest write mask must be .rgb, or .rgba (all) for dp3."),
            Fault::TooManyArithmetic(count) => write!(out, "error X5088: Too many arithmetic instruction slots used: {count}. Max. allowed (counting any co-issued pairs as 1) is 8."),
            Fault::OutputMissing(missing) => write!(out, "error X5090: r0 must be written by shader. Uninitialized {}: {}", Missing(*missing), listed(*missing)),
            Fault::ConstantTwice(register) => write!(out, "error X5224: {register} already def'd in the shader. "),
        }
    }
}
