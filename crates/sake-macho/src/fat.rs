//! 幾つもの CPU のプログラムを持つファイル (fat) から、一つを選ぶ。

use crate::bytes::{PAGE, length, word};
use crate::{Cpu, Refusal};

/// 表の見出しと、一行の大きさ。
const HEAD: u64 = 8;
const ROW: u64 = 20;

/// ファイルの中の一つのプログラム。
pub(crate) struct Slice {
    /// ファイルの先頭からの位置。
    pub at: u64,
    /// 大きさ。
    pub size: u64,
    /// 表に書かれた CPU。表の無いファイルなら `None`。
    pub told: Option<Cpu>,
}

/// 表の一行。
#[derive(Clone, Copy)]
struct Row {
    cpu: Cpu,
    at: u64,
    end: u64,
}

impl Row {
    /// 二行が両立しないか。
    ///
    /// # 契約
    /// - 後: 同じ CPU か、範囲が重なれば真
    #[flux_rs::spec(fn(&Self, &Self) -> bool)]
    fn clashes(&self, other: &Self) -> bool {
        let apart = if self.at <= other.at { self.end <= other.at } else { other.end <= self.at };
        self.cpu == other.cpu || !apart
    }
}

/// 表は最初の頁だけにある。ファイルが短ければ残りは 0 (ビッグエンディアン)。
///
/// # 契約
/// - 後: 最初の頁の位置 `at` の 32 ビット。ファイルに無いバイトは 0
///
/// 篩型で絞らない: 位置はどの値でも (ファイルに無ければ 0)
#[flux_rs::spec(fn(&[u8], u64) -> u32)]
fn cell(file: &[u8], at: u64) -> u32 {
    let mut value = [0; 4];
    let tail = usize::try_from(at).ok().and_then(|at| file.get(at..)).unwrap_or_default();
    for (to, from) in value.iter_mut().zip(tail) {
        *to = *from;
    }
    u32::from_be_bytes(value)
}

/// `number` 番目の行。
///
/// # 契約
/// - 拒む: 位置が 64 ビットを越えれば `None`
/// - 後: `number` 番目の行の CPU と範囲
///
/// 篩型で絞らない: 番号はどの値でも (越えれば None)
#[flux_rs::spec(fn(&[u8], u64) -> Option<Row>)]
fn row(file: &[u8], number: u64) -> Option<Row> {
    let start = number.checked_mul(ROW)?.checked_add(HEAD)?;
    let at = u64::from(cell(file, start.checked_add(8)?));
    let end = at.checked_add(u64::from(cell(file, start.checked_add(12)?)))?;
    Some(Row { cpu: Cpu { kind: cell(file, start), subtype: cell(file, start.checked_add(4)?) }, at, end })
}

/// 動かすプログラム。表の無いファイルは、それ自身が一つのプログラム。
///
/// # 契約
/// - 拒む: 表が最初の頁に収まらない、行の範囲が表に重なるかファイルの外、同じ CPU の行が二つある、または行どうしが重なれば `BadTable`。動かせる CPU の行が無ければ `OtherProcessor`
/// - 後: 動かせる行のうち点の最も高いもの。同じ点なら先のもの @test(every_file_starts_as_on_macos)
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&[u8]) -> Result<Slice, Refusal>)]
pub(crate) fn choose(file: &[u8]) -> Result<Slice, Refusal> {
    let size = length(file).ok_or(Refusal::NotExecutable)?;
    if word(file, 0).map(u32::swap_bytes) != Some(0xCAFE_BABE) {
        return Ok(Slice { at: 0, size, told: None });
    }
    let count = u64::from(cell(file, 4));
    let table = count.checked_mul(ROW).and_then(|rows| rows.checked_add(HEAD)).filter(|end| *end <= PAGE).ok_or(Refusal::BadTable)?;
    let mut rows: Vec<Row> = Vec::new();
    for number in 0..count {
        let new = row(file, number).ok_or(Refusal::BadTable)?;
        let outside = new.at < table || new.end > u64::from(u32::MAX) || new.end > size;
        if outside || rows.iter().any(|old| old.clashes(&new)) {
            return Err(Refusal::BadTable);
        }
        rows.push(new);
    }
    let mut best: Option<Row> = None;
    for row in rows {
        if row.cpu.grade() > best.map_or(0, |best| best.cpu.grade()) {
            best = Some(row);
        }
    }
    let Row { cpu, at, end } = best.ok_or(Refusal::OtherProcessor)?;
    Ok(Slice { at, size: end.checked_sub(at).ok_or(Refusal::BadTable)?, told: Some(cpu) })
}
