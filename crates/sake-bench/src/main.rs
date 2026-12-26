//! `sake-bench`: 性能を数で守るゲート ([`sake_bench::command`]、docs/perf.md) の開発の道具。
//!
//! 大域のアロケータは、確保の数を読むために [`sake_prof::alloc::Counting`] にする。

use std::process::ExitCode;

#[global_allocator]
static ALLOCATOR: sake_prof::alloc::Counting = sake_prof::alloc::Counting;

/// 引数を読めないときの終了コード。
const USAGE: u8 = 2;

/// 引数のとおりに測って照らした終了コード。
fn main() -> ExitCode {
    let args = match sake_prof::args::utf8() {
        Ok(args) => args,
        Err(arg) => {
            eprintln!("sake-bench: 引数 {} が UTF-8 でない", arg.display());
            return ExitCode::from(USAGE);
        }
    };
    sake_bench::command::main(args.into_iter())
}
