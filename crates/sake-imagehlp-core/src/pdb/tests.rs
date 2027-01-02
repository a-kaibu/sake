use proptest::prelude::*;

use super::*;

proptest! {
    /// ディレクトリと残りをつなぐと元のパスで、残りに区切りは無い。どの候補も同じ名前で終わる。
    #[test]
    fn candidates_end_with_the_file_name(pdb in "[a-z\\\\/.]{0,20}", beside in "[a-z]{0,4}", search in "[a-z;]{0,12}") {
        let pdb = pdb.as_bytes();
        let name = &pdb[directory(pdb).len()..];
        let clean = !name.contains(&b'\\') && !name.contains(&b'/');
        prop_assert!(clean);
        for candidate in candidates(pdb, beside.as_bytes(), search.as_bytes()) {
            let ends = candidate.ends_with(name);
            prop_assert!(ends);
        }
    }
}
