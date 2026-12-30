//! sake-meter: プロファイラーの計測点と記録器。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | (ここ) | 枠の種類 ([`Frame`])、計測器の約束 ([`Meter`])、何もしない計測器 ([`Off`]) |
//! | [`recorder`] | 枠の入れ子を木に集める記録器 (時間・入った回数・ゲストの命令・確保) |
//! | [`profile`] | 集めた記録の書き出しと読み込み (`sake-prof 2` の形式) |
//! | [`event`] | 時系列の出来事 (画面・入力・音・資源の量・API の引数・停止) |
//! | [`jit`] | 参照実行器へ落ちた理由と、翻訳したブロックの呼び出し |
//! | [`experience`] | 時系列から計算する体感の指標 (フレームの間隔・入力から表示まで・音の途切れ・資源の山) |
//!
//! 計測点は、実行統括 (crates/sake/src/run.rs) と翻訳の統括 (sake-wasm の `dispatch`) が置く。
//! 時計と確保の数えは使う側 (sake-prof のコマンド、sake-node) が [`recorder::Clock`] と
//! [`recorder::Allocs`] として与える。この crate は実時間を読まず、ホストに触れない。
//!
//! 計測をしない実行は [`Off`] を渡す。[`Off`] は何も覚えないので、計測点は実行の結果を変えない
//! (crates/sake/tests/profile.rs が、計測した実行と計測しない実行の結果が同じことを確かめる)。

mod frame;
pub use frame::{Frame, Phase, Gate, KomeOp, Guest};
mod off;
pub use off::Off;

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。
#[cfg(flux)]
extern crate flux_core;

pub mod capture;
pub mod event;
pub mod experience;
pub mod jit;
pub mod profile;
pub mod recorder;

pub use self::event::{Event, Gauge, Gauges, InputKind, Returned};
pub use self::jit::{BlockExit, BlockRun, Fallback, Tier};

use core::num::NonZeroU64;

/// 開いた枠の札。[`Meter::leave`] に渡して閉じる。写せないので、一度しか閉じられない。
#[must_use = "開いた枠は Meter::leave で閉じる"]
#[derive(Debug, PartialEq, Eq)]
pub struct Open {
    /// 開いた後の入れ子の深さ (1 から)。[`Off`] が返す札は 0。
    depth: usize,
}

impl Open {
    /// 深さ `depth` の枠の札。
    ///
    /// # 契約
    /// - 後: 開いた後の入れ子の深さが `depth` の札 @test(an_unclosed_frame_is_closed_by_its_parent_and_counted)
    pub const fn at(depth: usize) -> Open {
        Open { depth }
    }

    /// 開いた後の入れ子の深さ。
    ///
    /// # 契約
    /// - 後: 開いた後の入れ子の深さ @test(an_unclosed_frame_is_closed_by_its_parent_and_counted)
    #[must_use]
    pub const fn depth(&self) -> usize {
        self.depth
    }
}

/// 計測器: 計測点が枠の出入りと実行した命令の数を伝える相手。
///
/// 枠は入れ子にする: [`Meter::enter`] が返した札を、内側の枠を全て閉じてから [`Meter::leave`] へ
/// 渡す。閉じ忘れた内側の枠は、外側の枠を閉じるときに閉じ、閉じ忘れとして数える
/// ([`recorder::Recorder`])。
pub trait Meter {
    /// 枠 `frame` に入る。
    ///
    /// # 契約
    /// - 後: 今の枠の内側に `frame` を開き、その札を返す @test(nested_frames_add_up_to_their_parent)
    fn enter(&mut self, frame: Frame) -> Open;

    /// 札 `open` の枠を閉じる。
    ///
    /// # 契約
    /// - 後: `open` の枠と、その内側で閉じていない枠を閉じる。内側に閉じていない枠があったか、既に閉じた札なら閉じ忘れに数える @test(an_unclosed_frame_is_closed_by_its_parent_and_counted)
    fn leave(&mut self, open: Open);

    /// 今の枠でゲストの命令を `steps` 個実行した。
    ///
    /// # 契約
    /// - 後: 今の枠の命令の数に `steps` を足す @test(steps_land_on_the_innermost_frame)
    #[flux_rs::spec(fn(&mut Self, u64))]
    fn steps(&mut self, steps: u64);

    /// ゲストの呼び出しの連なりの標本を取る間隔 (命令の数)。取らないなら `None`。
    ///
    /// # 契約
    /// - 後: 標本を取る命令の間隔。取らないなら `None` @test(steps_land_on_the_innermost_frame)
    fn sampling(&self) -> Option<NonZeroU64>;

    /// ゲストのメモリの `at` にイメージ `name` を置いた (名前を付けるのに使う)。
    ///
    /// # 契約
    /// - 後: イメージの範囲と名前を覚える (同じ基底なら置き換える) @test(guest_frames_are_named_by_module_and_symbol)
    #[flux_rs::spec(fn(&mut Self, &str, core::ops::Range<u32>))]
    fn module(&mut self, name: &str, at: core::ops::Range<u32>);

    /// ゲストのアドレス `addr` に名前 `name` の関数がある (DLL の export)。
    ///
    /// # 契約
    /// - 後: アドレスの名前を覚える (同じアドレスなら置き換える) @test(guest_frames_are_named_by_module_and_symbol)
    #[flux_rs::spec(fn(&mut Self, u32, &str))]
    fn symbol(&mut self, addr: u32, name: &str);

    /// 仮想の時刻 `at_ns` (kome の時計、ナノ秒) に出来事 `event` があった。
    ///
    /// # 契約
    /// - 後: 出来事を実時間とともに覚える (上限を超えた分は捨てて数える) @test(events_are_kept_in_order_with_both_clocks)
    #[flux_rs::spec(fn(&mut Self, u64, Event))]
    fn event(&mut self, at_ns: u64, event: Event);

    /// 翻訳したブロックを一回呼んだ。
    ///
    /// # 契約
    /// - 後: 入口と段ごとに、呼んだ回数・命令の数・返った理由の回数を足す @test(block_runs_are_summed_per_entry_and_tier)
    fn block(&mut self, run: BlockRun);

    /// API `module!name` の呼び出しの引数と戻り値を記録するか (真を返したら、その呼び出しを一つ数える)。
    ///
    /// # 契約
    /// - 後: 記録する API に当たり、その API の記録した数が上限より少なければ真 (数を一つ増やす) @test(argument_capture_follows_patterns_and_limits)
    fn wants_args(&mut self, module: &str, name: &str) -> bool;

    /// 実装していない import `module!symbol` がある (`called` なら、呼ばれて実行を止めた)。
    ///
    /// # 契約
    /// - 後: import を覚える (同じものは一つにし、一度でも呼ばれたら呼ばれたとする) @test(missing_imports_are_kept_once)
    fn missing(&mut self, module: &str, symbol: &str, called: bool);

    /// 実行全体の数 `key` が `value` だった (同じ名前は置き換える)。
    ///
    /// # 契約
    /// - 後: 名前 `key` の数を `value` にする @test(any_profile_is_read_back_as_written)
    #[flux_rs::spec(fn(&mut Self, &str, u64))]
    fn stat(&mut self, key: &'static str, value: u64);
}

#[cfg(test)]
mod tests;
