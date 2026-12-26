//! 変異を当てる前の木で落ちる試験。cargo-mutants は、変異の無い木の試験が一本でも落ちると、変異を一つも試さずに終わる
//! (2026-12-25 の朝は、そのために全ての組が空振りした)。落ちる試験を先に調べて外し、残りの試験で変異を試す。

use std::collections::BTreeSet;

/// nextest の実行ファイルと試験の名前。
pub type Failure = (String, String);

/// nextest の出力で落ちた試験。結果の行は `状態 [ 時間] 実行ファイル 試験`。
#[must_use]
pub fn failures(output: &str) -> BTreeSet<Failure> {
    output
        .lines()
        .filter_map(|line| {
            let (status, rest) = line.trim_start().split_once(" [")?;
            let status = status.trim_end();
            if !(["FAIL", "TIMEOUT", "ABORT", "LEAK-FAIL"].contains(&status) || status.starts_with("SIG")) {
                return None;
            }
            let mut words = rest.split_once("] ")?.1.split_whitespace().rev();
            let (test, binary) = (words.next()?, words.next()?);
            Some((binary.to_owned(), test.to_owned()))
        })
        .collect()
}

/// `failed` を外した残りを選ぶ nextest の式。
#[must_use]
pub fn without(failed: &BTreeSet<Failure>) -> String {
    let each: Vec<String> = failed.iter().map(|(binary, test)| format!("(binary_id(={binary}) and test(={test}))")).collect();
    format!("not ({})", each.join(" or "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_a_test_fails_is_found_once() {
        let output = "        FAIL [   0.156s] sake::copies copies::once\n        PASS [   0.003s] demo tests::adds\n     TIMEOUT [ 480.000s] sake-x64 tests::slow\n     SIGSEGV [   0.010s] demo tests::crash\n        SLOW [> 10.000s] demo tests::long\n     Summary [   3.0s] 4 tests run: 1 passed, 3 failed\n        FAIL [   0.156s] sake::copies copies::once\n    test tests::broken ... FAILED\n";
        let found: Vec<Failure> = failures(output).into_iter().collect();
        let wanted = [("demo", "tests::crash"), ("sake-x64", "tests::slow"), ("sake::copies", "copies::once")].map(|(binary, test)| (binary.to_owned(), test.to_owned()));
        assert_eq!(found, wanted);
        assert_eq!(without(&failures("FAIL [ 1s] a t\nFAIL [ 1s] b u\n")), "not ((binary_id(=a) and test(=t)) or (binary_id(=b) and test(=u)))");
    }
}
