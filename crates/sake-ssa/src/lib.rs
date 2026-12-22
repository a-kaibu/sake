//! sake-ssa: Guest SSA。
//!
//! 一つの基本ブロックを、値の SSA (定数・ブロックの入口の状態・読み出した値・一語の演算・
//! 選択) と、順序のあるメモリの作用 (読み出し・書き込み) と、命令ごとの statepoint (命令の後の
//! レジスタ・フラグ・EIP を表す値) にする。フラグは演算の結果から作るビットの式で、命令の意味は
//! 参照実行器 (sake-cpu) と同じである。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`ir`] | 値・作用・statepoint・ブロック |
//! | [`isa`] | CPU の種類ごとの値の幅・入口の状態・作用 |
//! | [`lift`] | 命令の列からブロックを作る (持ち上げ) |
//! | [`lazy`] | 遅延したフラグ (状態に置いた演算と引数) から EFLAGS を作るブロック |
//! | [`eval`] | ブロックの実行 (参照実行器と同じ止まり方) |
//! | [`simplify`] | 定数の畳み込み・恒等式・共通部分式・不要な値の除去 |
//! | [`demand`] | ビットの需要 (値のどのビットが作用と状態へ書く値に届くか) と、状態の EFLAGS の書き方 |
//! | [`dedupe`] | 重複ロードの削減 (同じ番地・幅の読み出しの間に書き込みが無いとき) |
//! | [`support`] | どの命令を持ち上げるか (持ち上げない命令の種類は台帳 docs/ssa-ops.toml) |
//! | [`x64`] | 64 ビットの x86 のブロック・持ち上げ・実行 |
//! | [`arm64`] | Arm64 のブロック・持ち上げ・実行 |
//! | [`smt`] | 二つのブロックが同じ作用と statepoint を持つこと、または (メモリの模型で) 同じ結果になることの SMT-LIB2 の問い |
//!
//! 持ち上げは参照実行器との差分試験で、変換 ([`simplify`]) は変換の前後のブロックの同値を
//! SMT のソルバ (z3) で確かめる (翻訳の検証)。
#![no_std]

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。sake-lint の flux-scope。
#[cfg(flux)]
extern crate flux_core;

extern crate alloc;

/// 列挙と、その全ての種類を書いた順に一度ずつ並べた `ALL` を一緒に作る。`ALL` は SMT と評価の試験、無作為な
/// ブロックの生成、持ち上げない命令の台帳が回す一覧で、種類を足せば一覧にも並ぶので、一覧への足し忘れや
/// 別の種類の二度書きは書けない。
macro_rules! listed {
    ($(#[$meta:meta])* pub enum $name:ident { $($(#[$doc:meta])* $variant:ident,)* }) => {
        $(#[$meta])*
        pub enum $name { $($(#[$doc])* $variant,)* }

        impl $name {
            /// 全ての種類 (列挙に書いた順、一度ずつ)。
            pub const ALL: [$name; [$(stringify!($variant)),*].len()] = [$($name::$variant),*];
        }
    };
}

pub mod arm64;
mod build;
pub mod dedupe;
pub mod demand;
pub mod eval;
mod exact;
pub use self::exact::Rounding;
mod flags;
pub mod ir;
pub mod isa;
pub mod lazy;
pub mod lift;
pub mod simplify;
pub mod smt;
pub mod support;
pub mod x64;
