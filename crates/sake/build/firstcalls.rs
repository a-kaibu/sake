//! プロセスで最初の GetSystemMetrics の番号ごとの測定 (guest/oncemetricall.golden) を読む。

use std::collections::BTreeMap;

use crate::indexed::{signed};
use sake_tablegen::hex;

/// 小さい順の番号を、続き (両端を含む) にまとめる。
pub fn spans(indices: impl Iterator<Item = i32>) -> Vec<(i32, i32)> {
    let mut spans: Vec<(i32, i32)> = Vec::new();
    for index in indices {
        match spans.last_mut() {
            Some(last) if last.1.checked_add(1) == Some(index) => last.1 = index,
            _ => spans.push((index, index)),
        }
    }
    spans
}

/// 番号のプロセスで最初の呼び出しから分かること。
pub struct First {
    /// 一般の準備を済ませるか (続く SM_MIDEASTENABLED が最後のエラーを 0 にしない)。
    pub prepares: bool,
    /// SM_CXSIZE の準備も済ませるか (続く SM_CXSIZE が最後のエラーを 0 にしない)。
    pub sizes: bool,
}

/// guest/oncemetricall.golden の行 (書き方は guest/oncemetricall.c: 終了コードの下から二ビットずつ、最後の SM_CXSIZE、
/// SM_MIDEASTENABLED、もう一度、最初の呼び出しの後の最後のエラー。0 は 0、1 は変えない、2 は他) を番号の順に読む。
pub fn every_first(golden: &str) -> Result<BTreeMap<i32, First>, String> {
    let mut firsts = BTreeMap::new();
    for line in golden.lines() {
        let Some(rest) = line.strip_prefix("first ") else {
            continue;
        };
        let (index, code) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
        let code = hex(code)?;
        let field = |shift: u32| (code >> shift) & 3;
        let (size, clean) = (field(0), field(2));
        if code >> 8 != 0x10 || size > 1 || clean > 1 {
            return Err(format!("子の終了コードの形が違う行: {line}"));
        }
        firsts.insert(signed(index)?, First { prepares: clean == 1, sizes: size == 1 });
    }
    if firsts.is_empty() {
        return Err("guest/oncemetricall.golden に番号の行が無い".to_owned());
    }
    Ok(firsts)
}

/// 最初の呼び出しが一般の準備を済ませる番号と残す番号の二つの表。
#[must_use]
pub fn tables(firsts: &BTreeMap<i32, First>) -> String {
    let (mut prepares, mut leaves) = (Vec::new(), Vec::new());
    for (&index, first) in firsts {
        if first.prepares { prepares.push(index) } else { leaves.push(index) }
    }
    let mut out = sake_tablegen::debug_table("プロセスで最初の呼び出しが一般の準備を済ませる番号の続き (両端を含む、guest/oncemetricall.golden)。", "const FIRST_PREPARES", "(i32, i32)", &spans(prepares.into_iter()));
    out.push_str(&sake_tablegen::debug_table("プロセスで最初の呼び出しが一般の準備を残す番号の続き (両端を含む、guest/oncemetricall.golden)。", "const FIRST_LEAVES", "(i32, i32)", &spans(leaves.into_iter())));
    out
}
