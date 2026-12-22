//! 標準ライブラリと musl の上で動く、普通のコマンド: 標準入力の行を並べ替え、引数・数・捕まえた panic と共に書く。

use std::io::{self, Read as _, Write as _};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut text = String::new();
    if let Err(error) = io::stdin().read_to_string(&mut text) {
        eprintln!("標準入力: {error}");
        return ExitCode::FAILURE;
    }
    let mut lines: Vec<&str> = text.lines().collect();
    lines.sort_unstable();
    let sum: u64 = lines.iter().filter_map(|line| line.parse::<u64>().ok()).sum();
    let mut out = io::stdout().lock();
    for (at, argument) in std::env::args().skip(1).enumerate() {
        let _ = writeln!(out, "{at}: {argument:?}");
    }
    for line in &lines {
        let _ = writeln!(out, "{line}");
    }
    let mean = sum as f64 / lines.len() as f64;
    let _ = writeln!(out, "合計 {sum} 平均 {mean:.6} 平方根 {:e}", mean.sqrt());
    drop(out);
    let caught = std::panic::catch_unwind(|| lines[lines.len()]);
    println!("捕まえた {}", caught.is_err());
    ExitCode::from(7)
}
