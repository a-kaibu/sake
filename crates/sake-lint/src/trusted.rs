//! Flux の検査を外した所 (`#[flux_rs::trusted]`・`#[flux_rs::trusted_impl]`) を増やさない。
//!
//! 印は外した関数の中のあふれと添字の間違いを黙って通す。属性なので、書けなくする型は無い。

use crate::arch::{self, Ceiling};
use crate::{Repo, Report};

/// どの crate も、Flux の検査を外した所が表の `trusted` の数を超えない。
pub(crate) fn trusted_marks(repo: &Repo, report: &mut Report) {
    const HOW: &str = "Flux の読める形 (for の輪、一つずつの match、小さな関数) に書き直して印を消す";
    for component in arch::components(repo, report) {
        let root = component.root();
        let places: Vec<(&str, usize, String)> = repo
            .product()
            .filter(|(path, _)| path.starts_with(&root))
            .flat_map(|(path, text)| (1..).zip(text.lines()).filter(|(_, line)| line.trim_start().starts_with("#[flux_rs::trusted")).map(move |(line, _)| (path, line, "Flux の検査を外している".to_owned())))
            .collect();
        Ceiling { key: "trusted", most: component.trusted, what: "Flux の検査を外した所", how: HOW }.hold(&component, &places, report);
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn a_trusted_mark_is_found_up_to_the_ceiling() {
        let check = |ceiling: &str, text: &str| {
            let empty = ["dependencies", "host_io", "io_paths", "real_time", "thread_locals", "process_globals"].map(|key| format!("{key} = []\n")).concat();
            let table = format!("[component.sake-a]\nabout = \"a\"\nunsafe = false\n{ceiling}{empty}");
            found("flux-trusted", &[("architecture.toml", &table), ("crates/sake-a/src/a.rs", text), ("crates/sake-ab/src/a.rs", text)])
        };
        let two = "#[flux_rs::trusted]\nfn f() {}\nimpl A {\n    #[flux_rs::trusted_impl(reason = \"b\")]\n    fn g() {}\n}\n";
        assert_eq!(check("", two), ["crates/sake-a/src/a.rs:1", "crates/sake-a/src/a.rs:4"]);
        assert_eq!(check("trusted = 1\n", two), ["architecture.toml:1"]);
        assert_eq!(check("trusted = 2\n", two), [""; 0]);
        assert_eq!(check("trusted = 1\n", ""), ["architecture.toml:1"]);
        assert_eq!(check("", "// #[flux_rs::trusted] を書かない\n#[flux_rs::spec(fn() -> ())]\nfn f() {}\n"), [""; 0]);
    }
}
