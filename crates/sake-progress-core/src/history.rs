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

const HEADER: &str = "at\tcommit\tcalculations\tunexplained\tunproven\tswappable\ttrusted\tpure\tshell\thost\tlong_files\trefusals\trefusing_places";

/// 推移の表を書く (一行目は欄の名前)。
#[must_use]
pub fn write(samples: &[Sample]) -> String {
    let mut out = format!("{HEADER}\n");
    for one in samples {
        let Ceilings { calculations, unexplained, unproven, swappable, trusted } = one.ceilings;
        let ceilings = [calculations, unexplained, unproven, swappable, trusted].map(|count| count.to_string()).join("\t");
        let rest = [one.pure, one.shell, one.host, one.long_files, one.refusals, one.refusing_places].map(|count| count.to_string()).join("\t");
        out.push_str(&format!("{}\t{}\t{ceilings}\t{rest}\n", one.at, one.commit));
    }
    out
}

/// 推移の表を読む。欄は一行目の名前で探すので、後でやめた欄がある昔の表も読める。
///
/// # Errors
/// 欄の数が一行目と違う行、要る欄の無い表、数でない欄。行を黙って捨てると推移が消えるので、読めない表は誤りにする。
pub fn read(text: &str) -> Result<Vec<Sample>, String> {
    let mut lines = text.lines();
    let Some(header) = lines.next() else { return Ok(Vec::new()) };
    let names: Vec<&str> = header.split('\t').collect();
    lines.map(|line| row(&names, line).map_err(|error| format!("推移の表の行 {line:?}: {error}"))).collect()
}

fn row(names: &[&str], line: &str) -> Result<Sample, String> {
    let cells: Vec<&str> = line.split('\t').collect();
    if cells.len() != names.len() {
        return Err(format!("欄が {} 個 (一行目は {} 個)", cells.len(), names.len()));
    }
    let text = |name: &str| names.iter().zip(&cells).find_map(|(one, cell)| (*one == name).then_some(*cell)).ok_or_else(|| format!("欄 {name} が無い"));
    let number = |name: &str| text(name)?.parse::<usize>().map_err(|error| format!("欄 {name}: {error}"));
    Ok(Sample {
        at: text("at")?.to_owned(),
        commit: text("commit")?.to_owned(),
        ceilings: Ceilings {
            calculations: number("calculations")?,
            unexplained: number("unexplained")?,
            unproven: number("unproven")?,
            swappable: number("swappable")?,
            trusted: number("trusted")?,
        },
        pure: number("pure")?,
        shell: number("shell")?,
        host: number("host")?,
        long_files: number("long_files")?,
        refusals: number("refusals")?,
        refusing_places: number("refusing_places")?,
    })
}

/// 推移に `sample` を足す。同じコミットの行は置き換える。
pub fn add(samples: &mut Vec<Sample>, sample: Sample) {
    samples.retain(|one| one.commit != sample.commit);
    samples.push(sample);
    samples.sort_by(|a, b| a.at.cmp(&b.at));
}
