//! 遅延したフラグを作る関数の本体 (32 ビットの `OUT_DIR/flags.wasm`、64 ビットの `OUT_DIR/wide_flags.wasm`) を、ビルドのときに作る。
//!
//! 式を組み立てて簡約する仕事 (sake-ssa の materialize と簡約、約 93 万命令) はどのエンジンでも同じなので、
//! 実行の中では作らない。本体を作るのは製品と同じファイル (`src/flags.rs`・`src/ops.rs`) で、
//! 製品の試験が、組み込んだバイト列とそのファイルの作る本体が同じことを確かめる。

#[path = "src/flags.rs"]
mod flags;
#[path = "src/ops.rs"]
mod ops;
#[path = "src/wide/flags.rs"]
mod wide_flags;

use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for source in ["src/flags.rs", "src/ops.rs", "src/wide/flags.rs"] {
        println!("cargo::rerun-if-changed={source}");
    }
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    std::fs::write(out.join("flags.wasm"), flags::function().into_raw_body())?;
    std::fs::write(out.join("wide_flags.wasm"), wide_flags::function().into_raw_body())?;
    Ok(())
}
