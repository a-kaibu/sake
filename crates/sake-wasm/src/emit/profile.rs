//! 翻訳を重ねる段と、対象の性質。

use sake_cpu::exec::BlockLimit;
use crate::region::Regions;

/// [`TargetProfile::OPTIMIZING`] が翻訳する前に参照実行器で走らせる回数 (docs/measurements.md で選んだ)。
pub const COLD_RUNS: u32 = 8;

/// [`TargetProfile::OPTIMIZING`] が、翻訳する入口と一緒に一つの module へまとめて翻訳する冷たい入口の、参照実行器で
/// 入った回数の下限 (docs/measurements.md「ブロックをまとめて読み込む」で選んだ)。
pub const WARM_RUNS: u32 = COLD_RUNS - COLD_RUNS / 4;

/// ブロックをどの段で翻訳するか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tiering {
    /// baseline だけ。
    Baseline,
    /// baseline で翻訳し、この回数だけ走ったら最適化の段 ([`crate::tier`]) で作り直す (二つの段を同じ
    /// コードで比べる試験の形)。
    After(u32),
    /// 初めから最適化の段で翻訳する。最初の命令を持ち上げないブロックはその命令だけの baseline の
    /// ブロックに、最適化の段で作れないブロックは baseline のブロックにする。冷たい入口を参照実行器で
    /// 数えてから翻訳するので、baseline で数える段は要らない (baseline の翻訳と V8 の読み込みが二度に
    /// ならない。docs/measurements.md「baseline を経ずに最適化の段で翻訳する」)。
    Direct,
    /// [`Tiering::Direct`] と同じく初めから最適化する。直近二つの冷たい入口へ戻るか、一回の実行で
    /// 256 命令以上進んだら [`COLD_RUNS`]・[`WARM_RUNS`] を上限にして、計算が続く所を早く翻訳する。
    Adaptive,
}

/// 翻訳の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetProfile {
    /// 一つのブロックの命令の数の上限。参照実行器の区切り・baseline・最適化の段の全てがこの値を使う。
    pub block_limit: BlockLimit,
    /// どの段で翻訳するか。
    pub tiering: Tiering,
    /// 翻訳する前に、ブロックの入口へ参照実行器で何回入るか (0 なら初めて入るときに翻訳する)。
    /// 数回しか走らないコードは、翻訳と実行器の読み込み (V8 の `WebAssembly.Instance`) の方が
    /// 参照実行器で走らせるより重い。
    pub translate_after: u32,
    /// [`Tiering::Direct`]・[`Tiering::Adaptive`] で入口を翻訳するとき、参照実行器でこの回数以上入った (もうすぐ翻訳する) 冷たい入口も
    /// 一緒に翻訳し、一つの module にまとめて読み込む ([`crate::batch`])。V8 の module ごとの固定費を分け合う。
    /// `translate_after` 以上ならまとめない。
    pub batch_after: u32,
    /// 最適化の段が、分岐でつながるブロックを一つの関数にまとめるか。
    pub regions: Regions,
}

impl TargetProfile {
    /// baseline: ゲストのメモリの 1・2・4 バイトのアクセスは速い経路の表で引き ([`crate::fast`])、
    /// 外れたら import の関数で読み書きする。演算は import の意味定義を呼ぶ。Wasm の機能は MVP と
    /// 複数の値の結果 (multi-value)、複数の記憶 (multi-memory)、参照型と末尾呼び出し (つなぎ) を使う。
    pub const BASELINE: TargetProfile = TargetProfile { block_limit: BlockLimit::MAX, tiering: Tiering::Baseline, translate_after: 0, batch_after: 0, regions: Regions::Joined };

    /// 入口へ `COLD_RUNS` 回入るまで参照実行器で走らせ、それを超えた入口を最適化の段で翻訳する。
    pub const OPTIMIZING: TargetProfile = TargetProfile { block_limit: BlockLimit::MAX, tiering: Tiering::Direct, translate_after: COLD_RUNS, batch_after: WARM_RUNS, regions: Regions::Joined };

    /// V8 上の 32 ビット Windows。起動中に広く通る入口は翻訳・読み込みの費用を回収しにくいので、
    /// 短い周よりも長く参照実行器で走らせる。まとめるのは同じく四分の三まで届いた入口。
    pub const V8: TargetProfile = TargetProfile { tiering: Tiering::Adaptive, translate_after: 64, batch_after: 48, ..Self::OPTIMIZING };

    /// V8 上の 32 ビット Linux。コマンドは一度しか走らないコードが多い (gcc は driver・cc1・as・ld の
    /// 別々のプロセスになる) ので、長く参照実行器で走らせる (docs/measurements.md「Linux のコマンドは長く数えてから訳す」)。
    pub const V8_LINUX: TargetProfile = TargetProfile { translate_after: 64, batch_after: 48, ..Self::OPTIMIZING };

    /// 初めて入るときから最適化の段で翻訳する (意味の差分の試験で、最適化の段を必ず通すため。持ち上げない・
    /// 作れないブロックは [`Tiering::Direct`] のとおり baseline になる)。
    pub const OPTIMIZED_AT_ONCE: TargetProfile = TargetProfile { block_limit: BlockLimit::MAX, tiering: Tiering::Direct, translate_after: 0, batch_after: 0, regions: Regions::Joined };
}
