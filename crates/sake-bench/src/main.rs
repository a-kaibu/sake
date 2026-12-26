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
    let mut args = args.into_iter().peekable();
    // 命令の数は、自分を `bench --run-one <シナリオ>` で Cachegrind の下に起こして数える。先頭の `bench` は読み飛ばす。
    args.next_if(|first| first == sake_bench::command::COMMAND);
    sake_bench::command::main(args)
}
