//! `/proc/<番号>/limits` の内容。

use super::{Limits, UNLIMITED};

/// 資源の番号の順の、名前と単位。
const NAMES: [(&str, &str); super::RESOURCES] = [
    ("Max cpu time", "seconds"),
    ("Max file size", "bytes"),
    ("Max data size", "bytes"),
    ("Max stack size", "bytes"),
    ("Max core file size", "bytes"),
    ("Max resident set", "bytes"),
    ("Max processes", "processes"),
    ("Max open files", "files"),
    ("Max locked memory", "bytes"),
    ("Max address space", "bytes"),
    ("Max file locks", "locks"),
    ("Max pending signals", "signals"),
    ("Max msgqueue size", "bytes"),
    ("Max nice priority", ""),
    ("Max realtime priority", ""),
    ("Max realtime timeout", "us"),
];

impl Limits {
    /// `/proc/<番号>/limits` の内容。
    ///
    /// # 契約
    /// - 後: 見出しと、資源の番号の順に一行ずつ。名前・今の上限・上げられる上限・単位の欄は左に寄せて幅 25・20・20・10 で、上限なしは `unlimited` @test(sake-linux-core limits::tests::the_limits_are_listed_in_columns)
    #[must_use]
    pub fn listed(&self) -> Vec<u8> {
        let mut text = columns("Limit", ["Soft Limit", "Hard Limit"], "Units");
        for (limit, (name, unit)) in self.0.iter().zip(NAMES) {
            text.push_str(&columns(name, [&shown(limit.soft), &shown(limit.hard)], unit));
        }
        text.into_bytes()
    }
}

/// 上限の欄の字。
fn shown(value: u64) -> String {
    if value == UNLIMITED { "unlimited".to_owned() } else { value.to_string() }
}

/// 欄を並べた一行。単位の無い行は、単位の欄を書かない。
fn columns(name: &str, [soft, hard]: [&str; 2], unit: &str) -> String {
    let units = if unit.is_empty() { String::new() } else { format!("{unit:<10}") };
    format!("{name:<25} {soft:<20} {hard:<20} {units}\n")
}
