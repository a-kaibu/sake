//! `guest/mac` のプログラムを macOS の記録と比べる。

use sake_mac::end::End;

use super::common::hex;
use super::runs::execute;

/// `guest/mac` の `name` を作って動かし、終了コードと出力が macOS の記録と同じことを確かめる。
pub fn matches_record(name: &str, made: &str) {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac");
    let made = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(made);
    let file = sake_guestbuild::mac::objc(&source, &made, name, false).unwrap();
    let (end, out) = execute(&file, b"/private/tmp/a", &[b"a"], &[]);
    let golden = source.join("golden");
    let status: u8 = std::fs::read_to_string(golden.join(format!("{name}.exit"))).unwrap().trim().parse().unwrap();
    assert_eq!(end, End::Exited(status));
    assert_eq!(hex(&out), hex(&std::fs::read(golden.join(format!("{name}.stdout"))).unwrap()));
}
