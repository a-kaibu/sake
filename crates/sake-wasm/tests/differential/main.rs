//! 差分試験: 無作為な命令の列と状態を、参照実行器 (sake-cpu の exec::run) と baseline
//! (翻訳した Wasm を Wasm の解釈器 wasmi で動かす統括) で実行し、止まる理由・実行した命令の数・
//! CPU の状態・メモリが全て等しいことを確かめる。生成した module は全て wasmparser が検証する。
//!
//! - kinds: 命令の生成が全ての命令の種類 (`Op` の全ての変種) に届き、どれも参照実行器と一致する。
//! - rewrite: 自分を書き換えるプログラム、ホストの書き込み、コードキャッシュの上限。
//! - tier: 最適化の段へ上げたブロック (Guest SSA から作った Wasm)。
//! - batch: まとめた module (一つの module に幾つかのブロックの関数) と、製品の形でもうすぐ翻訳する入口をまとめる読み込み。
//! - cache: 置き場の同一性 (別のメモリ・境界の変更・別名からの書き込み) と、実行器へ返した module。
//! - fast: 速い経路の表で当たったアクセスを領域へ直に読み書きするブロック (baseline と最適化の段)。
//! - float: 80 ビットの値のままの x87 の計算の口と、その形のブロック (53 ビットでない精度)。
//! - cold: 翻訳する前に参照実行器で走らせる冷たい入口 (何度目の実行でも参照実行器と等しい)。
//! - encoding: 翻訳器が自分で書く Wasm の符号 (命令の本体、module の頭の後の code section) が wasm_encoder と同じ。
//! - lazy: 遅延したフラグを作る `flags` 関数と状態の記憶の読み戻しが、どの演算でも参照実行器の alu と等しい。
//! - limit: ブロックの命令の数の上限を、冷たい入口・baseline・最適化の段の全てが同じに守る。
//! - link: ブロックからブロックへ直に移るつなぎ (直接・間接の分岐、書き換え、別名、境界、実行量)。
//! - keep: 実行をまたいで残すつなぎ (API で戻っても残し、ホストの書き込み・対応・境界の変更で外す)。
//! - x87: x87 の速い経路の範囲の境の値と、全て埋まったスタックへ積む命令。
//! - mmx: MMX の命令の全ての形を最適化の段が計算することと、前提の外れた入口。
//! - wide: 64 ビットの CPU のブロックの module (速い経路と import、周の繰り返し、途中の出口)。
//! - wide_arm64・wide_run_arm64: Arm64 のブロックの module と統括。
//! - wide_calls: 呼び出しを含むループを一つの module にする 64 ビットの統括。
//! - wide_module・wide_pair・wide_ram: 上の試験が共に使う、module の実行・統括と参照実行器の組・メモリ。
//! - wide_run: 64 ビットの CPU のブロックを選んで動かす統括 (冷たい入口、つなぎ、書き換え、別名、対応の変更、境界、上限、速い経路)。
//! - metered: 計測器を渡した実行が渡さない実行と同じで、命令を全て一度ずつ数え、段に名前を付ける。

#[cfg(test)]
mod batch;
#[cfg(test)]
mod cache;
#[cfg(test)]
mod cold;
#[cfg(test)]
mod compare;
#[cfg(test)]
mod compiler;
#[cfg(test)]
mod encoding;
#[cfg(test)]
mod fast;
#[cfg(test)]
mod float;
#[cfg(test)]
mod harness;
#[cfg(test)]
mod keep;
#[cfg(test)]
mod kinds;
#[cfg(test)]
mod lazy;
#[cfg(test)]
mod limit;
#[cfg(test)]
mod link;
#[cfg(test)]
mod metered;
#[cfg(test)]
mod mmx;
#[cfg(test)]
mod packed;
#[cfg(test)]
mod parked;
#[cfg(test)]
mod region;
#[cfg(test)]
mod rewrite;
mod saved;
mod saved_narrow;
#[cfg(test)]
mod tier;
#[cfg(test)]
mod vector;
#[cfg(test)]
mod x87;
#[cfg(test)]
mod wide;
#[cfg(test)]
mod wide_arm64;
#[cfg(test)]
mod wide_calls;
#[cfg(test)]
mod wide_lazy;
#[cfg(test)]
mod wide_module;
#[cfg(test)]
mod wide_pair;
#[cfg(test)]
mod wide_ram;
#[cfg(test)]
mod wide_run;
#[cfg(test)]
mod wide_run_arm64;
mod unfused;
#[cfg(test)]
mod wide_vector;
