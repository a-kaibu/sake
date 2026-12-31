//! sake-ssa の試験。
//!
//! - alias: 別名の頁への書き込みを、重複ロードの削減が越えず、メモリの模型つきの問いが越えた変換を
//!   見逃さない。
//! - arm64: Arm64 のブロックとその変換が参照実行器 (sake-arm64) と一致する。
//! - arm64_vector: Arm64 の整数の SIMD の命令の持ち上げが参照実行器と一致する。
//! - atomic: 不可分な命令 (LOCK) の不可分さが解読・持ち上げ・変換を通って残り、重複ロードの削減が
//!   それを跨がない。
//! - codes: SMT の問いで作用を区別する番号が、演算ごとに違う。
//! - faults: 問いが最初に失敗したアクセスの番地・種類・幅の違いを見つけ、読み出しの幅を知り、書かない x87 の
//!   命令を越えて読み出しを使い回し、作用が触れる浮動小数点の状態が分かる。
//! - lazy: 遅延したフラグの演算の番号と式が参照実行器の alu と同じで、持ち上げた statepoint の EFLAGS を
//!   表し、表さない形を eval が拒む。
//! - lift: 持ち上げたブロックの実行 (eval) と、簡約したブロックの実行が、参照実行器
//!   (sake-cpu の exec::step を命令の数だけ) と止まり方・状態・メモリまで一致する (差分試験)。
//! - missed: 最適化の取りこぼし。後の命令が全て書き直すフラグの計算が、ブロックの終わりの状態に残らない
//!   (フラグを書かない形の命令の列と、終わりの状態の計算の大きさが同じ)。
//! - props: 走るたびに新しい種で、上の性質を確かめる。
//! - rewrite: 自分の命令を書き換えるブロック (直接と別名から) が、書き換えた命令の後で止まり、
//!   持ち上げ直して続けた結果が参照実行器と一致する。
//! - support: 持ち上げない命令の台帳の種類ごとに、ブロックがその前で終わる。`support` の答えが
//!   持ち上げの実際と一致する。
//! - smt: 簡約の前後のブロックの同値を z3 で確かめる (翻訳の検証)。問いが違いを
//!   見逃さないことも z3 で確かめる。
//! - vectors: 128 ビットの値の演算が欄の定義と同じで、問いの式と簡約がその値を保ち、一語の値との取り違えを拒む。
//! - wide: 64 ビットの CPU のブロックの試験の共通の部分。
//! - words: 一語の演算が整数の定義と同じで、問いの式の意味が実行と同じであり、割り算などの書き換えの前後が、32 ビットでも
//!   64 ビットでも同値である。
//! - x64: 64 ビットの x86 のブロックとその変換が参照実行器 (sake-x64) と一致する。
//! - x87: x87 の命令の列のブロックの翻訳の検証と、x87 の模型つきの問いが違いを見逃さないこと。

#[cfg(test)]
mod alias;
#[cfg(test)]
mod arm64;
#[cfg(test)]
mod arm64_float;
mod arm64_vector;
#[cfg(test)]
mod atomic;
#[cfg(test)]
mod codes;
#[cfg(test)]
mod faults;
#[cfg(test)]
mod harness;
#[cfg(test)]
mod lazy;
#[cfg(test)]
mod lift;
#[cfg(test)]
mod missed;
#[cfg(test)]
mod mmx;
#[cfg(test)]
mod props;
#[cfg(test)]
mod rewrite;
#[cfg(test)]
mod smt;
#[cfg(test)]
mod string;
#[cfg(test)]
mod support;
#[cfg(test)]
mod x87;
#[cfg(test)]
mod vectors;
#[cfg(test)]
mod wide;
#[cfg(test)]
mod words;
#[cfg(test)]
mod x64;
