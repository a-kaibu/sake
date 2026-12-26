//! 道の呼び出しの順の証明。

use super::*;

/// 開いた口は、終わりの無い図形を閉じると誤りを覚える。
#[kani::proof]
fn d2d_path_remembers_faults() {
    let mut path = Path::default();
    assert!(path.open().is_ok() && !path.failed());
    let _taken = path.take(Step::End(None));
    assert!(path.failed());
}
