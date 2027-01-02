//! guest/linux/process.c とそれが取り込むヘッダの、CPU で分ける所の書き方。
//!
//! `__aarch64__` の分岐の `#else` は i386 と x86-64 の両方が通る。番号や構造体を i386 のものにした `#else` は、x86-64 でも黙って
//! 翻訳でき、本物の Linux と sake が同じ誤った呼び出しをするので、照合でも見つからない。そこで、`__aarch64__` を見る分岐に `#else` が
//! あるときは、x86-64 の腕を名前で書く (`#elif defined(__x86_64__)` か、条件の式に `__x86_64__`)。

#[cfg(test)]
mod named {
    use std::path::Path;

    /// `source` の中で、x86-64 の腕を書いていない分岐の始まりの行番号。
    fn unnamed(source: &str) -> Vec<usize> {
        // 開いている条件ごとの (始まりの行、aarch64 を見るか、x86-64 を名前で書いたか、#else があるか)。
        let mut open: Vec<(usize, bool, bool, bool)> = Vec::new();
        let mut found = Vec::new();
        for (number, line) in source.lines().enumerate() {
            let Some(directive) = line.trim_start().strip_prefix('#').map(str::trim_start) else { continue };
            let named = directive.contains("__x86_64__");
            if directive.starts_with("if") {
                open.push((number.saturating_add(1), directive.contains("__aarch64__"), named, false));
            } else if directive.starts_with("elif") {
                if let Some(block) = open.last_mut() {
                    block.2 |= named;
                }
            } else if directive.starts_with("else") {
                if let Some(block) = open.last_mut() {
                    block.3 = true;
                }
            } else if directive.starts_with("endif")
                && let Some((at, true, false, true)) = open.pop()
            {
                found.push(at);
            }
        }
        found
    }

    #[test]
    fn an_else_after_aarch64_never_stands_for_x86_64() {
        assert_eq!(unnamed("#ifdef __aarch64__\n#else\n#endif\n"), [1]);
        assert_eq!(unnamed("#ifdef __aarch64__\n#elif defined(__x86_64__)\n#else\n#endif\n"), Vec::<usize>::new());
        assert_eq!(unnamed("#ifdef __aarch64__\n#endif\n#ifdef __i386__\n#else\n#endif\n"), Vec::<usize>::new());
        let linux = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/linux");
        let process = std::fs::read_to_string(linux.join("process.c")).unwrap();
        let included = process.lines().filter_map(|line| line.strip_prefix("#include \"")?.split('"').next());
        let mut wrong = Vec::new();
        for name in std::iter::once("process.c").chain(included) {
            let source = std::fs::read_to_string(linux.join(name)).unwrap();
            wrong.extend(unnamed(&source).into_iter().map(|line| format!("guest/linux/{name}:{line}")));
        }
        assert!(wrong.is_empty(), "x86-64 の腕を書いていない分岐: {wrong:#?}");
    }
}
