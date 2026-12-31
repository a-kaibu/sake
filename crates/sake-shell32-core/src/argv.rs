//! `CommandLineToArgvW` の、コマンド行を引数に分ける計算と、答えのブロックの中身。
//!
//! 全て Windows 実機 (guest/cmdargv.golden: 四つの字 `a` `"` `\` 空白 の長さ 5 までの全ての並びと、選んだ行) で測った。
//! - 初めの引数 (プログラムの名前) は、`"` で始まれば次の `"` まで、他は空白か制御の字まで。`\` も `"` もそのまま写す。
//!   空白で始まる行の初めの引数は空。
//! - 残りは空白とタブで分ける (改行は分けない)。`\` は `"` の前だけ二つで一つになり、奇数の後の `"` は字になる。
//!   続いた `"` は三つ目ごとに一つの字になる。

use sake_winapi::word::Word;
use sake_num::{Absent, OrAbsent as _};

/// `"` の単位。
const QUOTE: u16 = 0x22;
/// `\` の単位。
const BACKSLASH: u16 = 0x5C;

/// 引数の間の空きの単位か。
///
/// # 契約
/// - 後: 空白かタブなら真 @kani(argv_separators)
const fn blank(unit: u16) -> bool {
    matches!(unit, 0x20 | 0x09)
}

/// 引用の無いプログラムの名前を終える単位か (空白・タブ・改行を測った)。
///
/// # 契約
/// - 後: 空白と、それより小さい単位 (制御の字) なら真 @kani(argv_separators)
const fn ends_program(unit: u16) -> bool {
    unit <= 0x20
}

/// 空でない行 `line` (終わりの 0 を含めない) の引数。
///
/// # 契約
/// - 後: 上の規則で分けた引数 (一つ以上) @kani(argv_split_never_grows)
#[must_use]
pub fn split(line: &[u16]) -> Vec<Vec<u16>> {
    let (program, rest) = match line.strip_prefix(&[QUOTE]) {
        Some(quoted) => cut(quoted, |unit| unit == QUOTE),
        None => cut(line, ends_program),
    };
    let mut out = vec![program.to_vec()];
    let mut rest = after_blanks(rest);
    while !rest.is_empty() {
        let (argument, left) = argument(rest);
        out.push(argument);
        rest = after_blanks(left);
    }
    out
}

/// `ends` が真の初めの単位で分けた前と後 (その単位はどちらにも入れない)。
///
/// # 契約
/// - 後: 無ければ全てと空
fn cut(line: &[u16], ends: fn(u16) -> bool) -> (&[u16], &[u16]) {
    match line.iter().position(|&unit| ends(unit)) {
        Some(at) => (line.get(..at).absent_default(Absent::PastEnd), line.get(at.saturating_add(1)..).absent_default(Absent::PastEnd)),
        None => (line, &[]),
    }
}

/// 初めの空きを除いた残り。
///
/// # 契約
/// - 後: 空か、空きでない単位で始まる残り
fn after_blanks(line: &[u16]) -> &[u16] {
    let start = line.iter().position(|&unit| !blank(unit)).absent(Absent::NotFound, line.len());
    line.get(start..).absent_default(Absent::PastEnd)
}

/// `line` の初めの引数一つと、その後の残り。
///
/// # 契約
/// - 後: 引用の外の空きか終わりまでの引数。`\` と `"` は上の規則で畳む
fn argument(line: &[u16]) -> (Vec<u16>, &[u16]) {
    let mut out: Vec<u16> = Vec::new();
    let mut backslashes: usize = 0;
    // 開いた引用の数え: 0 は外、1 は中、2 は `""` の直後。
    let mut quotes: u8 = 0;
    let mut at: usize = 0;
    while let Some(&unit) = line.get(at) {
        if blank(unit) && quotes == 0 {
            break;
        }
        at = at.saturating_add(1);
        if unit != QUOTE {
            backslashes = if unit == BACKSLASH { backslashes.saturating_add(1) } else { 0 };
            out.push(unit);
            continue;
        }
        // `"` の前の `\` は二つで一つ。奇数なら残りの一つが `"` を字にする。
        let literal = backslashes % 2 == 1;
        out.truncate(out.len().saturating_sub(backslashes.div_ceil(2)));
        backslashes = 0;
        if literal {
            out.push(QUOTE);
        } else {
            quotes = quotes.saturating_add(1);
        }
        // 続いた `"` は三つ目ごとに字になる。
        while line.get(at) == Some(&QUOTE) {
            at = at.saturating_add(1);
            quotes = quotes.saturating_add(1);
            if quotes == 3 {
                out.push(QUOTE);
                quotes = 0;
            }
        }
        if quotes == 2 {
            quotes = 0;
        }
    }
    (out, line.get(at..).absent_default(Absent::PastEnd))
}

/// 引数 `arguments` を置くブロックの中身と、ブロックの先頭からの各引数の位置。
///
/// # 契約
/// - 拒む: 大きさが 32 ビットに収まらなければ `None`
/// - 後: `base` に置く、`word` の幅の番地の表 (引数ごとの番地と終わりの NULL) と、0 で終わる引数の並び
#[must_use]
pub fn block(base: u32, arguments: &[Vec<u16>], word: Word) -> Option<Vec<u8>> {
    let table = u32::try_from(arguments.len()).ok()?.checked_add(1)?.checked_mul(word.size())?;
    let mut bytes = Vec::new();
    let mut next = base.checked_add(table)?;
    for argument in arguments {
        bytes.extend_from_slice(pointer(u64::from(next), word).as_slice());
        let units = u32::try_from(argument.len()).ok()?.checked_add(1)?;
        next = next.checked_add(units.checked_mul(2)?)?;
    }
    bytes.extend_from_slice(pointer(0, word).as_slice());
    for argument in arguments {
        for unit in argument.iter().chain(&[0]) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
    }
    Some(bytes)
}

/// `address` の `word` の幅の並び。
///
/// # 契約
/// - 後: 下位から `word` のバイト数 @test(a_block_holds_its_arguments)
fn pointer(address: u64, word: Word) -> Vec<u8> {
    address.to_le_bytes().into_iter().take(if matches!(word, Word::Narrow) { 4 } else { 8 }).collect()
}

pub mod calls;
#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
