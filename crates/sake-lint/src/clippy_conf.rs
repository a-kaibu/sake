//! 規則 `clippy-disallowed`: 型と関数の禁止は clippy (clippy.toml の disallowed-types・disallowed-methods) が
//! 名前の解決で当てる。lint の文字列の検査で禁じない (レビュー 4db864a F09: 型で書ける規則を型へ)。
//!
//! この規則は、禁じる名前が全て clippy.toml にあり、CI が clippy を全ての Rust (ワークスペース、
//! ワークスペースの外の検査、fuzz) に `-D warnings` で走らせることを確かめる。

use serde::Deserialize;

use crate::{Repo, Report, Rule};

/// clippy の設定。
pub(crate) const CLIPPY: &str = "clippy.toml";

/// 禁じる型と理由の要点。
const TYPES: [&str; 4] = ["std::collections::HashMap", "std::collections::HashSet", "std::hash::RandomState", "std::hash::DefaultHasher"];
/// 禁じる関数。
const METHODS: [&str; 16] = [
    "kome::Kernel::observe",
    "std::env::args",
    "str::to_lowercase",
    "str::to_uppercase",
    "char::to_lowercase",
    "char::to_uppercase",
    "char::is_alphabetic",
    "char::is_alphanumeric",
    "char::is_lowercase",
    "char::is_uppercase",
    "char::is_numeric",
    "std::string::String::from_utf16",
    "std::string::String::from_utf16_lossy",
    "char::decode_utf16",
    "core::char::decode_utf16",
    "std::vec::Vec::try_reserve_exact",
];
/// 目標ごとにホストの libm で値が変わる f32・f64 の超越関数 (どちらの型でも禁じ、libm crate を使う)。
const TRANSCENDENTAL: [&str; 26] = [
    "sin", "cos", "tan", "sin_cos", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh", "exp", "exp2", "exp_m1", "ln", "ln_1p", "log", "log2", "log10", "powf", "powi", "cbrt", "hypot",
];
/// clippy を走らせる、ワークスペースの外の crate。
const OUTSIDE: [&str; 6] = ["checks/arm64-oracle", "checks/x86-oracle", "checks/testfloat", "checks/sst", "checks/win32-types", "fuzz"];
/// ワークスペースの普段の clippy が見ない Rust に clippy を走らせる台本。
const OUTSIDE_SH: &str = "scripts/ci/clippy-outside.sh";
/// Cargo.lock だけの変更では、ワークスペースの外の crate を検査しない (sake の全てを一から検査する)。
const EDITED: &str = "    if changed \"^$dir/.*\\.(rs|toml)$|$shared\"; then\n";

/// clippy.toml の禁止の欄。
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Conf {
    /// 禁じる型。
    #[serde(default)]
    disallowed_types: Vec<Entry>,
    /// 禁じる関数。
    #[serde(default)]
    disallowed_methods: Vec<Entry>,
}

/// 禁止の一つ。
#[derive(Deserialize)]
struct Entry {
    /// 名前。
    path: String,
    /// 理由 (clippy が違反と一緒に出す)。
    reason: String,
}

/// 禁じる名前が全て clippy.toml に理由と一緒にあり、CI が clippy を全ての Rust に走らせる。
pub fn clippy_disallowed(repo: &Repo, report: &mut Report) {
    let Some(conf) = crate::doc::load::<Conf>(repo, CLIPPY, report) else { return };
    let transcendental: Vec<String> = ["f32", "f64"].iter().flat_map(|ty| TRANSCENDENTAL.iter().map(move |name| format!("{ty}::{name}"))).collect();
    let methods: Vec<&str> = METHODS.iter().copied().chain(transcendental.iter().map(String::as_str)).collect();
    for (wanted, entries, kind) in [(&TYPES[..], &conf.value.disallowed_types, "disallowed-types"), (&methods[..], &conf.value.disallowed_methods, "disallowed-methods")] {
        for name in wanted {
            match entries.iter().find(|entry| entry.path == *name) {
                None => report.add(CLIPPY, 1, format!("{kind} に `{name}` が無い")),
                Some(entry) if entry.reason.trim().is_empty() => report.add(CLIPPY, 1, format!("{kind} の `{name}` に理由が無い")),
                Some(_) => {}
            }
        }
    }
    let ci = repo.text(crate::rules::CI).replace("\r\n", "\n");
    if !ci.contains("run: cargo clippy --workspace --all-targets --locked -- -D warnings\n") {
        report.add(crate::rules::CI, 1, "CI がワークスペースの全ての対象に clippy を -D warnings で走らせていない");
    }
    if !ci.contains("run: scripts/ci/clippy-outside.sh\n") {
        report.add(crate::rules::CI, 1, format!("CI が {OUTSIDE_SH} を走らせていない"));
    }
    let script = repo.text(OUTSIDE_SH);
    if !script.contains(EDITED) {
        report.add(OUTSIDE_SH, 1, "Cargo.lock だけの変更で、外の crate のために sake の全てを一から検査する (PR ごとに 45〜66 秒)");
    }
    let dirs: Vec<&str> = script.lines().find_map(|line| line.strip_prefix("for dir in ")?.strip_suffix("; do")).map_or_else(Vec::new, |dirs| dirs.split(' ').collect());
    for dir in OUTSIDE {
        if !dirs.contains(&dir) || !script.contains("(cd \"$dir\" && cargo clippy --all-targets --locked -- -D warnings)") {
            report.add(OUTSIDE_SH, 1, format!("{dir} に clippy を走らせていない"));
        }
    }
}

/// 自己試験: 外の Cargo.lock だけの変更でも、外の crate を検査する。
fn outside_for_locks(repo: &mut Repo) {
    repo.edit(OUTSIDE_SH, |text| text.replace("$dir/.*\\.(rs|toml)$|", "$dir/|"));
}

/// 自己試験: 順序の変わる入れ物の禁止が消える。
fn hash_map_allowed(repo: &mut Repo) {
    repo.edit(CLIPPY, |text| text.lines().filter(|line| !line.contains("\"std::collections::HashMap\"")).flat_map(|line| [line, "
"]).collect());
}

/// 自己試験: kome の保持を確かめない読み取りの禁止が消える。
fn observe_allowed(repo: &mut Repo) {
    repo.edit(CLIPPY, |text| text.replace("\"kome::Kernel::observe\"", "\"kome::Kernel::signal_count\""));
}

/// 自己試験: Windows と違う Unicode の大文字・小文字の表の禁止が消える。
fn unicode_case_allowed(repo: &mut Repo) {
    repo.edit(CLIPPY, |text| text.lines().filter(|line| !line.contains("\"char::to_uppercase\"")).flat_map(|line| [line, "\n"]).collect());
}

/// 自己試験: Windows と違う Unicode の文字の種類の禁止が消える。
fn unicode_kind_allowed(repo: &mut Repo) {
    repo.edit(CLIPPY, |text| text.lines().filter(|line| !line.contains("\"char::is_alphabetic\"")).flat_map(|line| [line, "\n"]).collect());
}

/// 自己試験: UTF-8 でない引数で panic する引数の読み方の禁止が消える。
fn env_args_allowed(repo: &mut Repo) {
    repo.edit(CLIPPY, |text| text.replace("\"std::env::args\"", "\"std::env::vars\""));
}

/// 自己試験: ホストの libm に任せる単精度の累乗の禁止が消える。
fn host_powf_allowed(repo: &mut Repo) {
    repo.edit(CLIPPY, |text| text.lines().filter(|line| !line.contains("\"f32::powf\"")).flat_map(|line| [line, "\n"]).collect());
}

/// 自己試験: ゲストの UTF-16 を String にして対になっていないサロゲートを壊す関数の禁止が消える。
fn utf16_to_string_allowed(repo: &mut Repo) {
    repo.edit(CLIPPY, |text| text.lines().filter(|line| !line.contains("\"std::string::String::from_utf16_lossy\"")).flat_map(|line| [line, "\n"]).collect());
}

/// 自己試験: 伸ばすたびに全体を写す確保の禁止が消える。
fn exact_growth_allowed(repo: &mut Repo) {
    repo.edit(CLIPPY, |text| text.replace("\"std::vec::Vec::try_reserve_exact\"", "\"std::vec::Vec::try_reserve\""));
}

/// 自己試験: fuzz に clippy を走らせない。
fn fuzz_unchecked(repo: &mut Repo) {
    repo.edit(OUTSIDE_SH, |text| text.replace("checks/win32-types fuzz; do", "checks/win32-types; do"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "clippy-disallowed",
    kind: crate::Kind::Structure,
    about: "型と関数の禁止 (順序の変わる入れ物・kome の保持を確かめない読み取り・UTF-8 でない引数で panic する std::env::args・Windows と違う Unicode の大文字小文字の表と文字の種類・ゲストの UTF-16 を String にして壊す関数・伸ばすたびに全体を写す確保・目標ごとに値の変わるホストの libm の超越関数) は clippy.toml の disallowed-types・disallowed-methods が名前の解決で当て、CI が clippy を全ての Rust に -D warnings で走らせる",
    check: clippy_disallowed,
    breaks: &[hash_map_allowed, observe_allowed, env_args_allowed, unicode_case_allowed, unicode_kind_allowed, utf16_to_string_allowed, host_powf_allowed, exact_growth_allowed, fuzz_unchecked, outside_for_locks],
};
