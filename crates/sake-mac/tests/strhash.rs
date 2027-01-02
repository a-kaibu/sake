//! `guest/mac/strhash.m` を自前の libSystem で動かし、`hash_search` と `asprintf` の答えを macOS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;
#[cfg(test)]
#[path = "common/record.rs"]
mod record;

#[cfg(test)]
mod strhash {
    use sake_mac::end::End;

    use crate::runs::execute;

    /// 行から、塊の大きさ (`room` の後の数) を除く。自前の `malloc` は macOS の大きさの区切りに合わせない。
    fn without_rooms(text: &str) -> Vec<String> {
        text.lines()
            .map(|line| {
                let mut words = line.split(' ').peekable();
                let mut kept = Vec::new();
                while let Some(word) = words.next() {
                    kept.push(word);
                    if word == "room" {
                        while words.next_if(|next| next.parse::<u64>().is_ok()).is_some() {}
                    }
                }
                kept.join(" ")
            })
            .collect()
    }

    /// 在る鍵の `hash_search` の戻り値と、置き換えの関数が呼ばれる時の中身。
    #[test]
    fn a_found_key_answers_like_macos() {
        crate::record::matches_record("strhash-found", "libc-strhash-found");
    }

    /// 表の列の番号、置き換え、`asprintf` の文字列、`arc4random_uniform` の範囲。
    #[test]
    fn tables_and_strings_are_made_like_macos() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac");
        let made = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("libc-strhash");
        let file = sake_guestbuild::mac::objc(&source, &made, "strhash", false).unwrap();
        let (end, out) = execute(&file, b"/private/tmp/a", &[b"a"], &[]);
        assert_eq!(end, End::Exited(0));
        let recorded = std::fs::read_to_string(source.join("golden/strhash.stdout")).unwrap();
        let (mut made, mut recorded) = (without_rooms(&String::from_utf8(out).unwrap()), without_rooms(&recorded));
        // (最後の行は引いた乱数の並びで変わる。範囲の外の答えの数だけを比べる)
        let over = |lines: &mut Vec<String>| lines.pop().and_then(|line| line.strip_prefix("below ").and_then(|rest| rest.split(' ').nth(1).map(str::to_owned)));
        assert_eq!(over(&mut made), over(&mut recorded));
        assert_eq!(made, recorded);
    }
}
