//! 契約の期待と、測った値との突き合わせ。

use super::*;

/// 期待。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expect {
    /// ちょうど 0 (一回ごとの差なら、増えも減りもしない)。
    Zero,
    /// この値以下。
    AtMost(i128),
    /// この値に等しい。
    Equal(i128),
}

impl Expect {
    /// `observed` が期待どおりか。
    ///
    /// # 契約
    /// - 後: Zero なら 0、AtMost(n) なら n 以下、Equal(n) なら n のとき `true` @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
    #[must_use]
    pub const fn holds(self, observed: i128) -> bool {
        match self {
            Expect::Zero => observed == 0,
            Expect::AtMost(limit) => observed <= limit,
            Expect::Equal(value) => observed == value,
        }
    }

    /// 期待の書き方 (診断の `expected` の値)。
    ///
    /// # 契約
    /// - 後: `== 0`・`<= n`・`== n` @test(sake-bench tests::a_broken_contract_reports_one_json_line)
    #[must_use]
    pub fn text(self) -> String {
        match self {
            Expect::Zero => "== 0".to_owned(),
            Expect::AtMost(limit) => format!("<= {limit}"),
            Expect::Equal(value) => format!("== {value}"),
        }
    }
}

/// 一つの確かめ: 観測した値と期待。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    /// 観測の名前 (表の数の名前、または差・比の説明)。
    pub name: String,
    /// 観測した値 (差は負にもなる)。
    pub observed: i128,
    /// 期待。
    pub expect: Expect,
}

/// 一つの契約を確かめた結果。
#[derive(Clone, Debug)]
pub struct Verdict {
    /// 契約。
    pub contract: Contract,
    /// 確かめ。
    pub checks: Vec<Check>,
}

impl Verdict {
    /// 破れた確かめ。
    ///
    /// # 契約
    /// - 後: 期待どおりでない確かめ (確かめの順) @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
    pub fn broken(&self) -> impl Iterator<Item = &Check> {
        self.checks.iter().filter(|check| !check.expect.holds(check.observed))
    }

    /// 契約を守ったか。
    ///
    /// # 契約
    /// - 後: 破れた確かめが無ければ `true` @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
    #[must_use]
    pub fn holds(&self) -> bool {
        self.broken().next().is_none()
    }

    /// 診断の一行の JSON: 規則・場面・結果・破れた観測と期待・証拠 (シナリオと再現の手順)。守っていれば
    /// 観測と期待の全てを書く。
    ///
    /// # 契約
    /// - 後: `{"rule":…,"case":…,"result":"ok"|"contract_violation","about":…,"observed":{…},"expected":{…},"evidence":{"scenarios":[…],"reproduce":…}}` @test(sake-bench tests::a_broken_contract_reports_one_json_line)
    #[must_use]
    pub fn json(&self) -> String {
        let holds = self.holds();
        let shown: Vec<&Check> = if holds { self.checks.iter().collect() } else { self.broken().collect() };
        let mut out = String::new();
        out.push_str(&format!("{{\"rule\":{},\"case\":{},\"result\":\"{}\",\"about\":{}", quote(self.contract.rule), quote(self.contract.case), if holds { "ok" } else { "contract_violation" }, quote(self.contract.about)));
        let fields = |out: &mut String, key: &str, value: fn(&Check) -> String| {
            out.push_str(&format!(",\"{key}\":{{"));
            for (index, check) in shown.iter().enumerate() {
                out.push_str(&format!("{}{}:{}", if index == 0 { "" } else { "," }, quote(&check.name), value(check)));
            }
            out.push('}');
        };
        fields(&mut out, "observed", |check| check.observed.to_string());
        fields(&mut out, "expected", |check| quote(&check.expect.text()));
        let scenarios: Vec<String> = self.contract.scenarios.iter().map(|name| quote(name)).collect();
        let reproduce: Vec<String> = self.contract.scenarios.iter().map(|name| format!("target/release/sake-bench --no-instructions --only {name}")).collect();
        out.push_str(&format!(",\"evidence\":{{\"scenarios\":[{}],\"reproduce\":{}}}}}", scenarios.join(","), quote(&reproduce.join(" && "))));
        out
    }
}

/// JSON の文字列。
///
/// # 契約
/// - 後: 引用符で囲み、引用符・逆斜線・制御文字を逃がした JSON の文字列 @test(sake-bench tests::a_broken_contract_reports_one_json_line)
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 表の値 (無ければ 0)。
///
/// # 契約
/// - 後: (scenario, name) の値。行が無ければ 0 @test(sake-bench tests::every_contract_detects_each_of_its_breakages)
#[must_use]
pub fn value(table: &Table, scenario: &str, name: &str) -> i128 {
    table.get(&(scenario.to_owned(), name.to_owned())).map_or(0, |value| i128::from(*value))
}
