//! 検査を選んで走らせる道具。リポジトリの頂で動かす。選び方は [`sake_ci`]。

mod bench;
mod build;
mod fonts;
mod git;
mod kikizake;
mod mutants;
mod run;
mod scope;
mod ship;
mod trace;

use std::path::Path;
use std::process::ExitCode;

use run::Share;
use sake_ci::again::Again;

const USAGE: &str = "使い方: sake-ci <命令>
BASE は変える前のコミット (origin/main など)。空なら全てを走らせる。組は `番目/数`。

  test BASE [組]       変更に関わる試験 (リンターを除く)
  kani BASE [組]       変更に関わる証明 (Kani と CBMC)
  kani-build           証明を解かずに、crate ごとに一つをコンパイルする
  flux BASE            変えたソースの篩型
  fresh [shipped]      CI がビルドの途中結果を戻した後に、ソースの時刻を合わせる
  trim [host]          CI がビルドの途中結果を残す前に、残さないものを消す
  lines BASE           変えたソースが、一つ 300 行までの上限に収まるか
  scope                CI のこの run で走らせるジョブを決める
  bench node           Node のホストの時間・記憶・数を、変更前と比べる
  bench counts         偽のホストで動かした試験のゲストの数を、変更前と比べる
  kikizake 置き場 [組]…  取り出した kikizake の Windows の記録と sake を照らす (組が無ければ全て)
  fonts [outlines]     機械のフォントを target/fonts に置く (outlines なら日本語の補助フォントだけ)
  ship                 配る sake_node.wasm を作って確かめる
  gpu                  シェーダーの WGSL を Chrome の WebGPU で実行し、CPU の答えと比べる
  mutants 引数...      cargo-mutants を走らせる。変異の無い木で落ちる試験は外して試し、赤にする
  map 組 置き場        組の試験を計測を入れて走らせ、通った関数を記録する
  maps 置き場...       記録を集めて、試験の通る関数の表を書く
  quiet ワークフロー   予定の実行で、PR の CI が順番を待っていれば飛ばすと答える
  reds                 CI で、main の全件の run で増えた赤を Issue にする
  fetch-maps           CI で、main の run が残した表を取ってくる";

/// 命令を行う。確かめたことが成り立てば真。
fn answer(args: &[&str]) -> Result<bool, String> {
    let base = |text: &'_ str| Some(text.to_owned()).filter(|text| !text.is_empty());
    match args {
        ["test-build"] => run::warm(),
        ["test", from] => run::tests(base(from).as_deref(), Share::read("1/1")?),
        ["test", from, share] => run::tests(base(from).as_deref(), Share::read(share)?),
        ["kani", from] => run::proofs(base(from).as_deref(), Share::read("1/1")?),
        ["kani", from, share] => run::proofs(base(from).as_deref(), Share::read(share)?),
        ["kani-build"] => run::proofs_built(),
        // 前の main の run で篩型の検査が落ちていれば、全てを検査する。
        ["flux", from] => run::refinements(base(from).filter(|_| !Again::parsed(&std::env::var("SAKE_AGAIN").unwrap_or_default()).flux).as_deref()),
        ["fresh"] => build::fresh(false, scope::keeps()),
        ["fresh", "shipped"] => build::fresh(true, scope::keeps()),
        ["trim"] => build::trim(false),
        ["trim", "host"] => build::trim(true),
        ["lines", from] => git::change(from).and_then(|change| sake_ci::length::within(&change)).map(|()| true),
        ["scope"] => scope::write(),
        ["reds"] => scope::said_reds(),
        ["bench", "node"] => bench::node(),
        ["bench", "counts"] => bench::counts(),
        ["kikizake", repo, suites @ ..] => kikizake::matched(repo, suites),
        ["fonts"] => fonts::placed(false),
        ["fonts", "outlines"] => fonts::placed(true),
        ["ship"] => ship::shipped(),
        ["gpu"] => run::gpu(),
        ["mutants", arguments @ ..] => mutants::run(arguments),
        ["map", share, place] => Share::read(share).and_then(|_| trace::record(share, Path::new(place))),
        ["maps", places @ ..] if !places.is_empty() => trace::join(places),
        ["quiet", workflow] => scope::quiet(workflow),
        ["fetch-maps"] => run::fetch_map(),
        ["traced", command @ ..] => trace::traced(command),
        [rustc, ..] if Path::new(rustc).file_stem().is_some_and(|name| name == "rustc" || name == "clippy-driver") => trace::compiled(args),
        _ => Err(USAGE.to_owned()),
    }
}

fn main() -> ExitCode {
    sake_guestbuild::tool::main("sake-ci", answer)
}
