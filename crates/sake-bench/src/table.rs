//! 計数の表 (シナリオごとに一つのファイル `<シナリオ>.tsv`、一行は `数の名前<TAB>値`) と、変更前の数との照らし合わせ。
//!
//! 表はリポジトリに置かない (こた 2026-12-20: PR ごとに数十のファイルが食い違い、PR 同士が必ず衝突した)。CI は
//! main との分かれ目 (変更前) を同じ機械で測って表に書き (`sake-bench --update --table <dir>`)、変更後をその表と
//! 照らす (`sake-ci bench counts`)。数は決まった入力 (偽のホストの仮想の時計) から決まるので、変更前より増えたら
//! 落ち、減った数は報告する (前後の差は CI の要約に出る)。増えることを認めた PR (ラベル `perf-increase`) は、
//! 増えた数も落とさずに報告する。ホストの CPU の命令の数 (`instructions`、Cachegrind) だけは C ライブラリの
//! 実装と機械で揺れるので、変更前の [`INSTRUCTION_LIMIT_PERCENT`] % を超えたら落ちる。

use std::collections::BTreeMap;

/// ホストの CPU の命令の数の欄の名前。
pub const INSTRUCTIONS: &str = "instructions";
/// ホストの CPU の命令の数が記録の何 % まで許すか。
pub const INSTRUCTION_LIMIT_PERCENT: u64 = 105;

/// 表のファイルの見出し (一行目)。
pub const HEADER: &str = "# 数\t値 (sake-bench --update が書く。docs/perf.md)";
/// 表のファイルの拡張子。ファイルの名前 (拡張子を除く) がシナリオ。
pub const EXTENSION: &str = "tsv";

/// シナリオと数の名前から値への表。
pub type Table = BTreeMap<(String, String), u64>;

/// シナリオ `scenario` のファイルの中身 `text` を表 `table` へ読む。
///
/// # 契約
/// - 拒む: 二つの欄でない行、整数でない値、同じ数が二度ある行は、その行番号と理由 @test(a_table_round_trips_and_refuses_bad_rows)
/// - 後: `#` で始まる行と空行を除いた全ての行を `table` に足す @test(a_table_round_trips_and_refuses_bad_rows)
/// - 失敗: 変えうる table — 拒んだ行の前の行は足してある
pub fn read(scenario: &str, text: &str, table: &mut Table) -> Result<(), String> {
    for (at, line) in text.lines().enumerate() {
        let number = at.saturating_add(1);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let (Some(name), Some(value), None) = (fields.next(), fields.next(), fields.next()) else {
            return Err(format!("{scenario} の {number} 行目: 数・値の二つの欄でない"));
        };
        let value = value.parse::<u64>().map_err(|error| format!("{scenario} の {number} 行目: 値 {value}: {error}"))?;
        if table.insert((scenario.to_owned(), name.to_owned()), value).is_some() {
            return Err(format!("{scenario} の {number} 行目: {name} が二度ある"));
        }
    }
    Ok(())
}

/// 表のシナリオ `scenario` のファイルの中身 (見出しと、数の名前の順の行)。
///
/// # 契約
/// - 後: read で同じシナリオの行に読み戻る文字列 @test(a_table_round_trips_and_refuses_bad_rows)
#[must_use]
pub fn write(table: &Table, scenario: &str) -> String {
    let mut out = format!("{HEADER}\n");
    for ((_, name), value) in table.iter().filter(|((owner, _), _)| owner == scenario) {
        out.push_str(&format!("{name}\t{value}\n"));
    }
    out
}

/// 照らし合わせの結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comparison {
    /// 落ちる理由 (空なら通る)。
    pub failures: Vec<String>,
    /// 落とさずに報告する変化 (減った数・認めた増加・新しい数・測らなくなった数)。
    pub notes: Vec<String>,
}

/// 増えることを認めるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Increase {
    /// 増えた数で落ちる (既定)。
    Refused,
    /// 増えた数を報告だけする (ラベル `perf-increase` の PR、main の上の比較)。
    Allowed,
}

/// 変更前の数 `before` と変更後の数 `measured` を照らす。`only` があれば、そのシナリオだけを照らす。
///
/// # 契約
/// - 後: `waived` に幅のある数は、変更前と幅の和 (命令の数は上限と幅の和) までは落とさずに報告する @test(a_waiver_covers_only_its_own_width)
/// - 後: 落ちる理由は、増えた数 (Increase::Refused のとき。命令の数は上限を超えたときだけ)。減った数・認めた増加・変更前に無い数・測らなくなった数は報告 @test(the_gate_refuses_increases_and_reports_the_rest) @test(the_gate_fails_exactly_on_increases)
#[must_use]
pub fn compare(before: &Table, measured: &Table, waived: &Table, only: Option<&str>, increase: Increase) -> Comparison {
    let mut out = Comparison::default();
    let wanted = |scenario: &str| only.is_none_or(|only| only == scenario);
    for ((scenario, name), value) in measured {
        let Some(old) = before.get(&(scenario.clone(), name.clone())) else {
            out.notes.push(format!("{scenario} の {name} ({value}) は変更前に無い新しい数"));
            continue;
        };
        let width = waived.get(&(scenario.clone(), name.clone())).copied().unwrap_or(0);
        let grew = if name == INSTRUCTIONS {
            let limit = old.saturating_mul(INSTRUCTION_LIMIT_PERCENT) / 100;
            (*value > limit.saturating_add(width)).then(|| format!("{scenario} の {name} が {value} で、上限 {limit} (変更前 {old} の {INSTRUCTION_LIMIT_PERCENT} %) と認めた幅 {width} を超えた"))
        } else {
            (*value > old.saturating_add(width)).then(|| format!("{scenario} の {name} が {old} から {value} に増えた (認めた幅 {width})"))
        };
        match (grew, increase) {
            (Some(reason), Increase::Refused) => out.failures.push(reason),
            (Some(reason), Increase::Allowed) => out.notes.push(format!("{reason} (増加を認めた)")),
            (None, _) if value < old => out.notes.push(format!("{scenario} の {name} が {old} から {value} に減った")),
            (None, _) if width > 0 && value > old => out.notes.push(format!("{scenario} の {name} が {old} から {value} に増えた (理由つきで認めた幅 {width})")),
            (None, _) => {}
        }
    }
    for (scenario, name) in before.keys() {
        if wanted(scenario) && !measured.contains_key(&(scenario.clone(), name.clone())) {
            out.notes.push(format!("{scenario} の {name} を測らなくなった"));
        }
    }
    out
}
