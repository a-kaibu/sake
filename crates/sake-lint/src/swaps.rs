//! 同じ基本の型の引数を並べない。
//!
//! `f(width: u32, height: u32)` は `f(height, width)` と呼んでもコンパイルが通る。意味ごとの型 (大きさ・位置・範囲・印) を
//! 取れば、取り違えは型の誤りになる。基本の型を使うこと自体は型では禁じられないので、公開の関数の形だけをここで見る。

use crate::arch::{self, Ceiling};
use crate::{Repo, Report};

/// 配る wasm に入る crate の `pub fn` と `pub trait` の関数は、同じ基本の型の引数を二つ以上取らない (他の言語が呼ぶ `extern "C"` は除く)。
///
/// まだ直していない crate は、表の `swappable` に今の数を上限として持ち、増やせない。
pub(crate) fn swappable_arguments(repo: &Repo, report: &mut Report) {
    const HOW: &str = "呼ぶ側が順を取り違えてもコンパイルが通る。意味ごとの型 (sake_geom::Size・Point・Span など) か、名前の付いた欄の構造体で受ける";
    for (component, files) in arch::shipped_facts(repo, report) {
        let mut swappable = Vec::new();
        for (path, facts) in files {
            swappable.extend(facts.swappable.iter().map(|(line, name)| (path, *line, format!("`{name}` は同じ基本の型の引数を二つ以上取る"))));
        }
        Ceiling { key: "swappable", most: component.swappable, what: "同じ基本の型の引数を二つ以上取る pub fn ", how: HOW }.hold(&component, &swappable, report);
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    /// 配る crate の `text` に、上限の行 `ceiling` で swappable-arguments を当てて見つけた所。
    fn swappable(ceiling: &str, text: &str) -> Vec<String> {
        let empty = ["dependencies", "host_io", "io_paths", "real_time", "thread_locals", "process_globals"].map(|key| format!("{key} = []\n")).concat();
        let table = format!("[component.sake-node]\nabout = \"a\"\nunsafe = false\n{ceiling}{empty}");
        found("swappable-arguments", &[("architecture.toml", &table), ("crates/sake-node/Cargo.toml", "[package]\n"), ("crates/sake-node/src/a.rs", text)])
    }

    #[test]
    fn arguments_the_caller_can_swap_are_found_up_to_the_ceiling() {
        let bad = [
            "pub fn f(width: u32, height: u32) {}",
            "impl A { pub const fn f(&self, a: bool, name: &str, b: bool) {} }",
            "pub fn f((first, count): (u32, u32)) {}",
            "pub fn f([width, height]: [i32; 2]) {}",
            "pub trait A { fn f(&mut self, at: u32, len: u32) -> bool; }",
            "pub trait A { fn f(at: u32, len: u32) -> u32 { at } }",
            "mod m { pub unsafe fn f(at: usize, (len, _): (usize, u8)) {} }",
        ];
        for text in bad {
            assert_eq!(swappable("", text), ["crates/sake-node/src/a.rs:1"], "{text}");
        }
        let good = [
            "pub fn f(at: u32, len: usize) {}",
            "fn f(a: u32, b: u32) {}",
            "pub(crate) fn f(a: u32, b: u32) {}",
            "pub(crate) trait A { fn f(a: u32, b: u32); }",
            "pub struct B; impl A for B { fn f(a: u32, b: u32) {} }",
            "#[unsafe(no_mangle)]\npub extern \"C\" fn f(a: u32, b: u32) {}",
            "pub fn f(size: Size<u32>, at: Point<u32>, bytes: &[u8], more: &[u8]) {}",
            "pub fn f(rows: [u32; 4], one: u32) {}",
            "#[cfg(test)]\nmod tests { pub fn f(a: u32, b: u32) {} }",
        ];
        for text in good {
            assert_eq!(swappable("", text), [""; 0], "{text}");
        }
        let two = bad.map(|text| format!("{text}\n")).into_iter().take(2).collect::<String>();
        assert_eq!(swappable("swappable = 1\n", &two), ["architecture.toml:1"]);
        assert_eq!(swappable("swappable = 2\n", &two), [""; 0]);
        assert_eq!(swappable("swappable = 1\n", ""), ["architecture.toml:1"]);
    }
}
