//! ゲストのヘッダの検査が、誤った呼び出しの翻訳を止めること。

use std::fs;
use std::path::Path;

use sake_guestbuild::{Language, Machine, compile};
use sake_harness::Scratch;

/// `buffer` のバイト数の置き場に長さ `size` で設定を読むゲスト。
fn asking(buffer: usize, size: usize) -> String {
    let header = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/sock.h");
    let header = header.display().to_string().replace('\\', "/");
    format!("#include \"{header}\"\nvoid entry(void) {{\n    char value[{buffer}];\n    int length;\n    ExitProcess((DWORD)ask_option(0, 6, 1, value, {size}, &length));\n}}\n")
}

/// 置き場より長い長さで設定を読むゲスト (guest/sockend.c が一度した誤り) は翻訳できず、同じ長さなら翻訳できる。
#[test]
fn an_option_longer_than_its_buffer_does_not_compile() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("option-size")?;
    for (name, buffer, size, compiles) in [("equal", 4, 4, true), ("shorter", 4, 3, true), ("longer", 4, 5, false), ("double", 4, 8, false)] {
        fs::write(scratch.path().join(format!("{name}.c")), asking(buffer, size))?;
        assert_eq!(compile(Machine::X86, scratch.path(), scratch.path(), name, Language::C, &[]).is_ok(), compiles, "{name}");
    }
    Ok(())
}
