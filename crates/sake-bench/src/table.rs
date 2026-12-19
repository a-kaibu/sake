//! 計数の表 (docs/perf-counts/<シナリオ>.tsv) と、測った数との照らし合わせ。
//!
//! シナリオごとに一つのファイルで、一行は `数の名前<TAB>値`。一つのシナリオの数を書き直す変更は、そのファイルだけを
//! 変える (他のシナリオの記録と競合しない)。数は決まった入力 (偽のホストの仮想の時計) から
//! 決まるので、記録と違えば落ちる: 増えたら退行、減ったら記録を書き直す (`--update`)。
//! ホストの CPU の命令の数 (`instructions`、Cachegrind) だけは C ライブラリの実装が CPU で変わるので、
//! 記録の [`INSTRUCTION_LIMIT_PERCENT`] % を超えたら落ちる。

use std::collections::BTreeMap;

/// ホストの CPU の命令の数の欄の名前。
pub const INSTRUCTIONS: &str = "instructions";
/// ホストの CPU の命令の数が記録の何 % まで許すか。
pub const INSTRUCTION_LIMIT_PERCENT: u64 = 105;

/// 表のファイルの見出し (一行目)。
pub const HEADER: &str = "# 数\t値 (sake bench --update が書く。docs/perf.md)";
/// 表のファイルの拡張子。ファイルの名前 (拡張子を除く) がシナリオ。
pub const EXTENSION: &str = "tsv";

/// シナリオと数の名前から値への表。
pub type Table = BTreeMap<(String, String), u64>;

/// シナリオ `scenario` のファイルの中身 `text` を表 `table` へ読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 二つの欄でない行、整数でない値、同じ数が二度ある行は、その行番号と理由 @test(a_table_round_trips_and_refuses_bad_rows)
/// - 後: `#` で始まる行と空行を除いた全ての行を `table` に足す @test(a_table_round_trips_and_refuses_bad_rows)
/// - 変える: table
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
/// - 前: なし
/// - 後: read で同じシナリオの行に読み戻る文字列 @test(a_table_round_trips_and_refuses_bad_rows)
#[must_use]
pub fn write(table: &Table, scenario: &str) -> String {
    let mut out = format!("{HEADER}\n");
    for ((_, name), value) in table.iter().filter(|((owner, _), _)| owner == scenario) {
        out.push_str(&format!("{name}\t{value}\n"));
    }
    out
}

/// 記録 `recorded` と測った数 `measured` を照らす。`only` があれば、そのシナリオだけを照らす。
///
/// # 契約
/// - 前: なし
/// - 後: 落ちる理由の全て: 記録より増えた数・減った数 (命令の数は上限を超えたときだけ)、記録に無い数、測らなかった記録の数。空なら通る @test(the_gate_refuses_every_kind_of_change) @test(the_gate_passes_only_identical_counts)
#[must_use]
pub fn compare(recorded: &Table, measured: &Table, only: Option<&str>) -> Vec<String> {
    let mut failures = Vec::new();
    let wanted = |scenario: &str| only.is_none_or(|only| only == scenario);
    for ((scenario, name), value) in measured {
        let Some(old) = recorded.get(&(scenario.clone(), name.clone())) else {
            failures.push(format!("{scenario} の {name} ({value}) が記録に無い。sake bench --update で書く"));
            continue;
        };
        if name == INSTRUCTIONS {
            let limit = old.saturating_mul(INSTRUCTION_LIMIT_PERCENT) / 100;
            if *value > limit {
                failures.push(format!("{scenario} の {name} が {value} で、上限 {limit} (記録 {old} の {INSTRUCTION_LIMIT_PERCENT} %) を超えた"));
            }
        } else if value > old {
            failures.push(format!("{scenario} の {name} が {old} から {value} に増えた"));
        } else if value < old {
            failures.push(format!("{scenario} の {name} が {old} から {value} に減った。sake bench --update で記録を書き直す"));
        }
    }
    for (scenario, name) in recorded.keys() {
        if wanted(scenario) && !measured.contains_key(&(scenario.clone(), name.clone())) {
            failures.push(format!("{scenario} の {name} を測らなかった (要らなければ sake bench --update で消す)"));
        }
    }
    failures
}
