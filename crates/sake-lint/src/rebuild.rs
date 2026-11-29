//! wasmi の Store の作り直しで、前のゲストのメモリを別の `Vec` へ写さない (レビュー c874c9f の Wasmi の
//! コードキャッシュの解放)。
//!
//! 作り直しの間に並ぶのは前の Store と新しい Store のゲストのメモリだけで、増えた常駐の記憶はゲストの
//! メモリの 1.25 倍を超えない (crates/sake-wasmi/tests/rebuild.rs が 4/16/64 MiB で測る。写していた
//! ときは 2.0 倍)。

use crate::{Repo, Report};

/// 規則の説明。
pub(crate) const ABOUT: &str = "wasmi の Store の作り直しは前のゲストのメモリから直に写し、別の Vec へ写さない。増えた常駐の記憶を測る試験がある";
/// wasmi の実行器。
const WASMI_RS: &str = "crates/sake-wasmi/src/lib.rs";
/// 作り直しの記憶を測る試験。
const TEST_RS: &str = "crates/sake-wasmi/tests/rebuild.rs";
/// 作り直しの中で、ゲストのメモリを丸ごと写し取る呼び出し。
const COPIES: [&str; 6] = ["to_vec", "to_owned", "clone", "collect", "extend_from_slice", "copy_from_slice"];

/// 作り直しが写し取らないことと、測る試験があることを確かめる。
pub fn one_copy(repo: &Repo, report: &mut Report) {
    let rebuild = crate::syntax::functions(WASMI_RS, repo.text(WASMI_RS), "rebuild", report);
    if rebuild.is_empty() {
        report.add(WASMI_RS, 1, "Store を作り直す rebuild が無い");
    }
    for copy in COPIES {
        if rebuild.iter().any(|rebuild| rebuild.calls.contains(copy)) {
            report.add(WASMI_RS, 1, format!("rebuild がゲストのメモリを {copy} で写し取っている (前の Store のメモリから直に build へ渡す)"));
        }
    }
    report.keeps(
        repo,
        &[
            (TEST_RS, "for mib in [4u64, 16, 64] {", "測るゲストのメモリの大きさを減らすと、大きさに比例する写しを見落とす"),
            (TEST_RS, "let limit = guest / 4 * 5;", "上限を緩めると、前の内容を別の Vec へ写す (2.0 倍) のを見落とす"),
            (TEST_RS, "std::fs::write(\"/proc/self/clear_refs\", \"5\")", "常駐の最大を戻さないと、作り直しの前の最大を測る"),
        ],
    );
}

/// 自己試験: 作り直しが前の内容を Vec へ写す。
pub(crate) fn copied_guest(repo: &mut Repo) {
    repo.edit(WASMI_RS, |text| text.replacen("build(shared.guest.data(&shared.store))?;", "build(&shared.guest.data(&shared.store).to_vec())?;", 1));
}

/// 自己試験: 上限を 2 倍に緩める。
pub(crate) fn loosened_limit(repo: &mut Repo) {
    repo.edit(TEST_RS, |text| text.replacen("/ 4 * 5;", "* 2;", 1));
}

/// 自己試験: 大きいゲストのメモリを測らない。
pub(crate) fn fewer_sizes(repo: &mut Repo) {
    repo.edit(TEST_RS, |text| text.replacen("[4u64, 16, 64]", "[4u64]", 1));
}
