//! Node の試験に渡す wasm。CI は同じ run の全ての組で一つを使い、手元では試験の前に一度作る。

use std::path::PathBuf;

use sake_ci::pick::Choice;
use sake_ci::suite::{NODE, Picked};
use sake_guestbuild::run;

use super::{cargo, picks};

/// scope と試験で同じ判定をする。初めて加わった試験と、前に落ちてやり直す試験も含む。
pub(crate) fn needed(chosen: &Choice<Picked>) -> bool {
    picks(chosen, |binary| binary.split("::").next() == Some(NODE))
}

/// 取り寄せたものが無ければ、前のビルドのファイルを拾わずに cargo に確かめさせる。
pub(super) fn prepared(chosen: &Choice<Picked>) -> Result<Option<PathBuf>, String> {
    if !needed(chosen) {
        return Ok(None);
    }
    let dir = if let Some(dir) = std::env::var_os("SAKE_TEST_WASM_DIR").filter(|value| !value.is_empty()) {
        PathBuf::from(dir)
    } else {
        // CI は、main の残した wasm の途中結果のある置き場に作る (.github/actions/restore の `node`)。手元は試験と同じ target。
        let target = std::env::var("SAKE_NODE_TARGET_DIR").ok().filter(|value| !value.is_empty()).unwrap_or_else(|| "target".to_owned());
        run(&mut cargo(&["build", "-p", NODE, "--target", "wasm32-unknown-unknown", "--release", "--locked", "--target-dir", &target]))?;
        PathBuf::from(target).join("wasm32-unknown-unknown/release")
    };
    let path = dir.join("sake_node.wasm");
    path.canonicalize().map(Some).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sake_ci::map::Test;
    use sake_ci::suite::Part;

    #[test]
    fn only_node_tests_need_the_release_build() {
        assert!(needed(&Choice::All));
        let known = |binary: &str| Choice::Some(Picked {
            known: [Test { binary: binary.to_owned(), name: "reads".to_owned() }].into(),
            ..Picked::default()
        });
        assert!(needed(&known("sake-node::linux")));
        assert!(needed(&known(NODE)));
        assert!(!needed(&known("sake-node-other::linux")));
        assert!(!needed(&known("sake::guests")));
        let fresh = [("sake-node::mac".to_owned(), Part::Whole)].into();
        assert!(needed(&Choice::Some(Picked { fresh, ..Picked::default() })));
        assert_eq!(prepared(&Choice::Some(Picked::default())), Ok(None));
    }
}
