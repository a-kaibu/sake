//! `guest/mac/unwind.m` を自前の libSystem で動かし、`_Unwind_*` の出すものを macOS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;

#[cfg(test)]
mod unwinding {
    use std::path::{Path, PathBuf};

    use sake_mac::end::End;

    use crate::common::hex;
    use crate::runs;

    /// 後始末と捕捉の着地、残るレジスタ、捕まえ手の無い投げ、枠をたどる順、例外の消去。
    #[test]
    fn exceptions_unwind_as_on_macos() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac");
        let made = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("unwinding");
        let file = sake_guestbuild::mac::objc(&source, &made, "unwind", false).unwrap();
        let (end, out) = runs::execute(&file, b"/private/tmp/a", &[b"a"], &[]);
        let golden = source.join("golden");
        let status: u8 = std::fs::read_to_string(golden.join("unwind.exit")).unwrap().trim().parse().unwrap();
        assert_eq!(end, End::Exited(status));
        assert_eq!(hex(&out), hex(&std::fs::read(golden.join("unwind.stdout")).unwrap()));
    }
}
