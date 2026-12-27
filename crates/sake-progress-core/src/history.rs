//! 静的な数の一回分と、その推移の表 (history.tsv)。

use crate::debt::Ceilings;

/// ある版の、ソースを読むだけで数えられる数。
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Sample {
    /// コミットの日時 (UTC の `YYYY-MM-DDTHH:MM`)。
    pub at: String,
    /// コミットの短い名前。
    pub commit: String,
    /// 上限の合計。
    pub ceilings: Ceilings,
    /// 幅ごとに手で書いた表 (win64/apis.tsv) の行。
    pub wide_rows: usize,
    /// 純粋な crate の製品の行。
    pub pure: usize,
    /// ゲストの状態に触る crate の製品の行 (ホストに触るファイルを除く)。
    pub shell: usize,
    /// ホストに触るファイルの製品の行。
    pub host: usize,
    /// 300 行を超える .rs ファイル。
    pub long_files: usize,
    /// 扱わない使い方の種類 (`<DLL>Case` の列挙子)。
    pub refusals: usize,
    /// 断る所 (`unsupported(` の呼び出し)。
    pub refusing_places: usize,
}

const HEADER: &str = "at\tcommit\tcalculations\tunexplained\tunproven\tswappable\ttrusted\twide_rows\tpure\tshell\thost\tlong_files\trefusals\trefusing_places";

/// 推移の表を書く (一行目は欄の名前)。
#[must_use]
pub fn write(samples: &[Sample]) -> String {
    let mut out = format!("{HEADER}\n");
    for one in samples {
        let Ceilings { calculations, unexplained, unproven, swappable, trusted } = one.ceilings;
        let ceilings = [calculations, unexplained, unproven, swappable, trusted].map(|count| count.to_string()).join("\t");
        let rest = [one.wide_rows, one.pure, one.shell, one.host, one.long_files, one.refusals, one.refusing_places].map(|count| count.to_string()).join("\t");
        out.push_str(&format!("{}\t{}\t{ceilings}\t{rest}\n", one.at, one.commit));
    }
    out
}

/// 推移の表を読む。欄の数が合わない行は読まない (欄を増やす前の行)。
#[must_use]
pub fn read(text: &str) -> Vec<Sample> {
    text.lines().filter(|line| *line != HEADER).filter_map(row).collect()
}

fn row(line: &str) -> Option<Sample> {
    let cells: Vec<&str> = line.split('\t').collect();
    let [at, commit, calculations, unexplained, unproven, swappable, trusted, wide_rows, pure, shell, host, long_files, refusals, refusing_places] = cells.as_slice() else {
        return None;
    };
    let number = |text: &str| text.parse::<usize>().ok();
    Some(Sample {
        at: (*at).to_owned(),
        commit: (*commit).to_owned(),
        ceilings: Ceilings {
            calculations: number(calculations)?,
            unexplained: number(unexplained)?,
            unproven: number(unproven)?,
            swappable: number(swappable)?,
            trusted: number(trusted)?,
        },
        wide_rows: number(wide_rows)?,
        pure: number(pure)?,
        shell: number(shell)?,
        host: number(host)?,
        long_files: number(long_files)?,
        refusals: number(refusals)?,
        refusing_places: number(refusing_places)?,
    })
}

/// 推移に `sample` を足す。同じコミットの行は置き換える。
pub fn add(samples: &mut Vec<Sample>, sample: Sample) {
    samples.retain(|one| one.commit != sample.commit);
    samples.push(sample);
    samples.sort_by(|a, b| a.at.cmp(&b.at));
}
