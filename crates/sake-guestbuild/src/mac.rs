//! `guest/mac` の Objective-C を clang と ld64.lld で x86-64 の macOS の実行ファイルにする (SDK は使わない)。

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::{run, tool};

/// `source/NAME.m` を `made` に作り、その中身を返す。`arc` なら ARC で翻訳する。
///
/// # Errors
///
/// 道具を起動できないか失敗した、または出力を読み書きできない。
pub fn objc(source: &Path, made: &Path, name: &str, arc: bool) -> Result<Vec<u8>, String> {
    fs::create_dir_all(made).map_err(|error| format!("{}: {error}", made.display()))?;
    let (object, binary) = (made.join(format!("{name}.o")), made.join(name));
    let mut compile = Command::new(tool("clang"));
    compile.args(["-target", "x86_64-apple-macos13", "-fobjc-runtime=macosx-13", "-ffreestanding", "-O1", "-c"]);
    if arc {
        compile.arg("-fobjc-arc");
    }
    run(compile.arg(source.join(format!("{name}.m"))).arg("-o").arg(&object))?;
    let mut link = Command::new(tool("ld64.lld"));
    link.args(["-arch", "x86_64", "-platform_version", "macos", "13.0", "13.0", "-headerpad", "0x400", "-o"]).arg(&binary).arg(&object);
    for library in ["libobjc.tbd", "libSystem.tbd", "Foundation.tbd", "CoreFoundation.tbd", "AppKit.tbd", "CoreGraphics.tbd", "Cocoa.tbd", "Security.tbd", "libz.tbd", "libiconv.tbd"] {
        link.arg(source.join(library));
    }
    run(&mut link)?;
    fs::read(&binary).map_err(|error| format!("{}: {error}", binary.display()))
}
