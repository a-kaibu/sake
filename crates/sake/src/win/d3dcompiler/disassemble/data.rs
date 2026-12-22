//! 本体の中の付録の資料 (注釈・即値の定数の表) の文。

use super::{Look, Style};
use super::numbers::number;
use super::opcodes::Numbers;
use super::text::{NOTE, OPCODE, Text};

/// 付録の資料の番号。
pub(super) const NUMBER: u32 = 0x35;
/// 番号の付く、シェーダーの伝言の種類。
pub(super) const MESSAGE: u32 = 4;
/// 注釈の種類。
const COMMENT: u32 = 0;
/// 即値の定数の表の種類。
const CONSTANTS: u32 = 3;
/// 表の二つ目からの行の字下げ。
const INDENT: &str = ",\n                              ";

/// 種類 `kind` の資料 `content` を文にする。
///
/// # 契約
/// - 変える: text
/// - 後: 注釈は最初の NUL までの文字、定数の表は 4 語ずつの行、他は読めない資料という文 @test(sake::guests d3dasmflags::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類も中身もどの値でも
#[flux_rs::spec(fn(&mut Text, Look, u32, &[u32]))]
pub(super) fn write(text: &mut Text, look: Look, kind: u32, content: &[u32]) {
    match kind {
        COMMENT => {
            let bytes: Vec<u8> = content.iter().flat_map(|word| word.to_le_bytes()).take_while(|&byte| byte != 0).collect();
            text.open(NOTE);
            text.push("// COMMENT: ");
            text.bytes(&bytes);
            text.close();
        }
        CONSTANTS => {
            let rows: Vec<String> = content.as_chunks::<4>().0.iter().map(|row| format!("{{ {}}}", row.map(|value| number(Numbers::Guess, look.has(Style::Hex), value)).join(", "))).collect();
            text.mark(OPCODE, "dcl_immediateConstantBuffer");
            text.push(&format!(" {{ {} }}", rows.join(INDENT)));
        }
        _ => text.push("undecipherable custom data"),
    }
}
