//! Direct3D のシェーダーのコードを読み、実行する。状態を持たず、入力と定数から出力を作る。
//!
//! 版ごとの命令の並びは版の名前のモジュールに置く。どの版でも、レジスターの一つの値は四つの単精度の値で、数の扱いは [`lane`] にまとめる。

pub mod input;
pub mod lane;
pub mod ps;
pub mod vs;
#[cfg(test)]
mod tests;

/// レジスターの一つの値 (x, y, z, w)。
pub type Value = [f32; 4];

/// コードを受けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// 実機が D3DERR_INVALIDCALL を返す。
    Invalid,
    /// 答えを測っていない語。
    Unmeasured,
}

/// コードの終わり。
const END: u32 = 0x0000_FFFF;
/// 注釈の命令。
const COMMENT: u32 = 0xFFFE;
/// 定数を置く命令。後ろの五語 (書き先と四つの浮動小数点) は引数の印で区切れない。
pub const DEF: u32 = 81;
/// 引数の語の印。
const OPERAND: u32 = 0x8000_0000;

/// 版の語の後ろの命令の並び。命令の語と、引数の語。注釈は除く。
///
/// # 契約
/// - 拒む: 終わりの語が無いか、語が足りなければ [`Fault::Invalid`]
/// - 後: 終わりの語までの命令 @test(sake_d3d9_core::common::shader::vs::parsing_never_stops)
///
/// 篩型で絞らない: どの語の列でも (収まらなければ拒む)
pub fn instructions(mut rest: &[u32]) -> Result<Vec<(u32, &[u32])>, Fault> {
    let mut found = Vec::new();
    loop {
        let (&token, after) = rest.split_first().ok_or(Fault::Invalid)?;
        if token == END {
            return Ok(found);
        }
        let comment = (token & OPERAND == 0 && token & 0xFFFF == COMMENT).then_some((token >> 16) & 0x7FFF);
        let count = match comment {
            Some(length) => usize::try_from(length).or(Err(Fault::Invalid))?,
            None if token == DEF => 5,
            None => after.iter().take_while(|word| **word & OPERAND != 0).count(),
        };
        let (operands, next) = after.split_at_checked(count).ok_or(Fault::Invalid)?;
        if comment.is_none() {
            found.push((token, operands));
        }
        rest = next;
    }
}
