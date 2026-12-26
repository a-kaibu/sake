//! `guest/mac` の Objective-C を clang と ld64.lld で実行ファイルにし、自前の libobjc で終わりまで動かす。
//!
//! 実行ファイルはリポジトリに置かない。道具が無ければ失敗する (`SAKE_LLVM_BIN` で道具の場所を指せる)。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;

#[cfg(test)]
mod messaging {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use sake_guestbuild::{run, tool};
    use sake_mac::end::{End, Messaging, Name, Unsupported};

    use crate::common::hex;
    use crate::runs;

    /// `guest/mac/NAME.m` を x86-64 の macOS の実行ファイルにする。
    fn build(name: &str, arc: bool) -> Vec<u8> {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac");
        let made = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("messaging");
        std::fs::create_dir_all(&made).unwrap();
        let (object, binary) = (made.join(format!("{name}.o")), made.join(name));
        let mut compile = Command::new(tool("clang"));
        compile.args(["-target", "x86_64-apple-macos13", "-fobjc-runtime=macosx-13", "-ffreestanding", "-O1", "-c"]);
        if arc {
            compile.arg("-fobjc-arc");
        }
        run(compile.arg(source.join(format!("{name}.m"))).arg("-o").arg(&object)).unwrap();
        let mut link = Command::new(tool("ld64.lld"));
        link.args(["-arch", "x86_64", "-platform_version", "macos", "13.0", "13.0", "-o"]).arg(&binary).arg(&object);
        run(link.arg(source.join("libobjc.tbd")).arg(source.join("libSystem.tbd"))).unwrap();
        std::fs::read(binary).unwrap()
    }

    fn execute(name: &str, arc: bool) -> (End, String) {
        let (end, out) = runs::execute(&build(name, arc), b"/private/tmp/a", &[b"a"], &[]);
        (end, hex(&out))
    }

    /// 改行で終わる行を並べた出力の 16 進。
    fn printed(lines: &[&str]) -> String {
        hex(&lines.iter().flat_map(|line| [line.as_bytes(), b"\n"]).collect::<Vec<_>>().concat())
    }

    /// メッセージ・継承・super・カテゴリ・nil・参照の数・自動解放の入れ子。
    #[test]
    fn messages_run_as_the_methods_say() {
        let lines = [
            "shape 4 15",
            "triangle 3 7",
            "extra 1 2 3 4 5 2.50 0.50 3",
            "shape triangle",
            "nil 0",
            "still 4",
            "dealloc shape",
            "inner",
            "dealloc shape",
            "outer",
            "dealloc triangle",
            "done",
        ];
        assert_eq!(execute("objc", false), (End::Exited(0), printed(&lines)));
    }

    /// ARC: 戻り値は自動解放せずに手渡され、書き換えた強い参照はその場で、残りは `.cxx_destruct` で手放される。
    #[test]
    fn strong_references_are_released() {
        let lines = ["dealloc 3", "built 4", "dealloc 1", "dealloc 2", "dealloc 4", "done"];
        assert_eq!(execute("arc", true), (End::Exited(0), printed(&lines)));
    }

    /// クラスに無いセレクタは、名前を添えて止まる。パイプの stdout に溜めた分は、他の対応範囲の外と同じく書かれない。
    #[test]
    fn an_unknown_selector_stops() {
        let stopped = End::Unsupported(Unsupported::Messaging(Messaging::Selector(Name::new(b"fly"))));
        assert_eq!(execute("unknown", false), (stopped, printed(&[])));
    }
}
