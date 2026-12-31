//! 翻訳した実行で比べるゲストのうち、自身の記録や源を変えたもの。実機の選び方には使わない。

use std::collections::BTreeSet;

use crate::guests::Rows;

/// 変更した `own` のうち、今の一覧で翻訳した実行の比較を指定したもの。
pub(super) fn names(own: &BTreeSet<String>, known: &Rows) -> BTreeSet<String> {
    own.iter().filter(|name| known.get(*name).is_some_and(|row| row.get("translated").is_some())).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guests;
    use crate::repo::repo;

    #[test]
    fn translated_names_only_include_changed_declared_guests() {
        let repo = repo(&[("guest/guests.toml", "[[guest]]\nname = \"alpha\"\ntranslated = \"Western\"\n\n[[guest]]\nname = \"beta\"\n\n[[guest]]\nname = \"gamma\"\ntranslated = \"Western\"\n")]);
        let own = BTreeSet::from(["alpha".to_owned(), "beta".to_owned(), "missing".to_owned()]);
        let known = guests::listed(&repo).unwrap();
        assert_eq!(names(&own, &known), BTreeSet::from(["alpha".to_owned()]));
        assert!(names(&BTreeSet::new(), &known).is_empty());
    }
}
