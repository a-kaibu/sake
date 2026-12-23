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

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。sake-lint の flux-scope。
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

/// 枠: 時間を数える単位。入れ子にして木にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Frame {
    /// ランタイムの段。
    Phase(Phase),
    /// 実装している Win32 API か COM の方法 (モジュールと名前)。
    Api {
        /// モジュール (小文字、拡張子なし) か、COM のインターフェイスのモジュール。
        module: &'static str,
        /// 関数の名前 (COM なら `インターフェイス::方法`)。
        name: &'static str,
    },
    /// API でない境界の入口。
    Gate(Gate),
    /// 実行統括が呼ぶ kome の操作。
    Kome(KomeOp),
    /// ゲストの関数 (標本を取った時のゲストの呼び出しの連なりの一段)。
    Guest(Guest),
    /// 参照実行器で命令を実行する (落ちた理由ごと)。
    Fallback(Fallback),
}

/// ランタイムの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Phase {
    /// 実行ファイルの解析・配置・最初のスレッドの用意。
    Start,
    /// kome の Effect の処理 (待ちの完了・スレッドの終わり・I/O の要求を互換層とホストへ渡す)。
    Effects,
    /// ホストの I/O の終端を集めて kome へ伝える。
    Collect,
    /// ホストの入力を互換層へ渡す。
    Inputs,
    /// 出力 (音・画面) をホストへ渡す。
    Output,
    /// 実行できるスレッドが無く、次の出来事まで眠る。
    Idle,
    /// 実行権を借りてゲストの命令を実行する (実行器の中)。
    Execute,
    /// ゲストの呼び出しの連なりの標本を取る (計測そのものの費用)。
    Sample,
    /// 実行権を返した後の処理 (境界の入口・例外)。
    Service,
    /// ゲストの例外を扱う。
    Exception,
    /// 実行を終えた後の後始末と資源の確かめ。
    Finish,
    /// baseline の段で翻訳する (切り出し・解読・Wasm の生成)。
    Translate,
    /// Guest SSA に持ち上げる。
    Lift,
    /// Guest SSA を簡約する。
    Simplify,
    /// 重複した読み出しを除く。
    Dedupe,
    /// 最適化の段の Wasm を作る。
    Emit,
    /// 実行器が module を読み込む (V8 なら `WebAssembly.Module`・`Instance` を作る)。
    Instantiate,
    /// 読み込んだ module を初めて呼ぶ (V8 の遅延コンパイルを含む)。
    FirstCall,
    /// ブロックをつなぎの表に置く。
    Link,
    /// 上限に届いて翻訳の置き場を空にする。
    Flush,
}

/// API でない境界の入口。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Gate {
    /// スレッドの開始関数からの復帰。
    ThreadReturn,
    /// 手続きの呼び出しからの復帰。
    CallbackReturn,
    /// 音の出力装置の通知のスレッド。
    WaveService,
    /// マルチメディアの時計のスレッド。
    TimerService,
    /// DLL の初期化と TLS の関数を呼んでから開始関数へ移る入口。
    Attach,
    /// 例外ハンドラからの復帰と、入れ子の登録のハンドラ。
    Exception,
    /// 実装していない関数。
    Missing,
    /// 32 ビットの関数から 16 ビットのプログラムへの戻り先。
    Segmented,
    /// x64 のコードが呼ぶ関数と、32 ビットの関数から x64 のコードへの戻り先。
    Wide,
    /// どの入口でもない境界のアドレス。
    Unknown,
}

/// 実行統括が呼ぶ kome の操作 (同じ名前の `kome::Kernel` のメソッド)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KomeOp {
    /// `Kernel::grant`
    Grant,
    /// `Kernel::relinquish`
    Relinquish,
    /// `Kernel::advance`
    Advance,
    /// `Kernel::poll_effect`
    PollEffect,
    /// `Kernel::complete`
    Complete,
    /// `Kernel::publish_io`
    PublishIo,
    /// `Kernel::release_io`
    ReleaseIo,
}

/// ゲストの呼び出しの連なりの一段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Guest {
    /// 入口のアドレスが分かる関数 (直接の `call rel32` の呼び先)。
    Entry(u32),
    /// 入口の分からない関数 (間接の `call` で呼ばれた)。値はその呼び出しの戻り先。
    Called(u32),
    /// 呼び出しの連なりが見つからない所で実行していた (値は実行していたアドレスの 4 KiB の頁)。
    Page(u32),
}

impl Phase {
    /// 全ての段 (表示と試験が全てを並べるのに使う)。
    pub const ALL: [Phase; 20] = [
        Phase::Start,
        Phase::Effects,
        Phase::Collect,
        Phase::Inputs,
        Phase::Output,
        Phase::Idle,
        Phase::Execute,
        Phase::Sample,
        Phase::Service,
        Phase::Exception,
        Phase::Finish,
        Phase::Translate,
        Phase::Lift,
        Phase::Simplify,
        Phase::Dedupe,
        Phase::Emit,
        Phase::Instantiate,
        Phase::FirstCall,
        Phase::Link,
        Phase::Flush,
    ];

    /// 書き出しに使う名前 (段どうしで重ならない)。
    ///
    /// # 契約
    /// - 後: 段ごとに違う名前 @test(frame_names_are_distinct_and_read_back)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Phase::Start => "起動",
            Phase::Effects => "Effectの処理",
            Phase::Collect => "I/Oの終端",
            Phase::Inputs => "入力",
            Phase::Output => "出力",
            Phase::Idle => "待ち",
            Phase::Execute => "実行",
            Phase::Sample => "標本",
            Phase::Service => "サービス",
            Phase::Exception => "例外",
            Phase::Finish => "後始末",
            Phase::Translate => "翻訳(baseline)",
            Phase::Lift => "持ち上げ(SSA)",
            Phase::Simplify => "簡約",
            Phase::Dedupe => "重複ロードの削減",
            Phase::Emit => "生成(最適化の段)",
            Phase::Instantiate => "読み込み(instantiate)",
            Phase::FirstCall => "初回呼び出し",
            Phase::Link => "つなぎ",
            Phase::Flush => "置き場を空にする",
        }
    }
}

impl Gate {
    /// 全ての入口。
    pub const ALL: [Gate; 10] = [Gate::ThreadReturn, Gate::CallbackReturn, Gate::WaveService, Gate::TimerService, Gate::Attach, Gate::Exception, Gate::Missing, Gate::Segmented, Gate::Wide, Gate::Unknown];

    /// 書き出しに使う名前。
    ///
    /// # 契約
    /// - 後: 入口ごとに違う名前 @test(frame_names_are_distinct_and_read_back)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Gate::ThreadReturn => "スレッドの復帰",
            Gate::CallbackReturn => "呼び出しの復帰",
            Gate::WaveService => "音の通知",
            Gate::TimerService => "マルチメディアの時計",
            Gate::Attach => "DLLの初期化",
            Gate::Exception => "例外の配送",
            Gate::Segmented => "16 ビットへの復帰",
            Gate::Wide => "x64 の関数の入口",
            Gate::Missing => "実装していない関数",
            Gate::Unknown => "知らない入口",
        }
    }
}

impl KomeOp {
    /// 全ての操作。
    pub const ALL: [KomeOp; 7] = [KomeOp::Grant, KomeOp::Relinquish, KomeOp::Advance, KomeOp::PollEffect, KomeOp::Complete, KomeOp::PublishIo, KomeOp::ReleaseIo];

    /// `kome::Kernel` のメソッドの名前。
    ///
    /// # 契約
    /// - 後: 操作ごとに違う、kome のメソッドの名前 @test(frame_names_are_distinct_and_read_back)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            KomeOp::Grant => "grant",
            KomeOp::Relinquish => "relinquish",
            KomeOp::Advance => "advance",
            KomeOp::PollEffect => "poll_effect",
            KomeOp::Complete => "complete",
            KomeOp::PublishIo => "publish_io",
            KomeOp::ReleaseIo => "release_io",
        }
    }
}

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
    ///
    /// 篩型で絞らない: 深さは入れ子に応じた任意の値。札と枠の対応は呼び出しをまたぐ状態の性質で篩型の範囲の外
    #[flux_rs::spec(fn(usize) -> Open)]
    pub const fn at(depth: usize) -> Open {
        Open { depth }
    }

    /// 開いた後の入れ子の深さ。
    ///
    /// # 契約
    /// - 後: 開いた後の入れ子の深さ @test(an_unclosed_frame_is_closed_by_its_parent_and_counted)
    ///
    /// 篩型で絞らない: 深さは入れ子に応じた任意の値 (作ったときの深さそのまま)
    #[must_use]
    #[flux_rs::spec(fn(&Open) -> usize)]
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
    /// - 変える: self
    fn enter(&mut self, frame: Frame) -> Open;

    /// 札 `open` の枠を閉じる。
    ///
    /// # 契約
    /// - 後: `open` の枠と、その内側で閉じていない枠を閉じる。内側に閉じていない枠があったか、既に閉じた札なら閉じ忘れに数える @test(an_unclosed_frame_is_closed_by_its_parent_and_counted)
    /// - 変える: self
    fn leave(&mut self, open: Open);

    /// 今の枠でゲストの命令を `steps` 個実行した。
    ///
    /// # 契約
    /// - 後: 今の枠の命令の数に `steps` を足す @test(steps_land_on_the_innermost_frame)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 命令の数は実行に応じた任意の値 (0 も上限までもありうる)
    #[flux_rs::spec(fn(&mut Self, u64))]
    fn steps(&mut self, steps: u64);

    /// ゲストの呼び出しの連なりの標本を取る間隔 (命令の数)。取らないなら `None`。
    ///
    /// # 契約
    /// - 後: 標本を取る命令の間隔。取らないなら `None` @test(steps_land_on_the_innermost_frame)
    fn sampling(&self) -> Option<NonZeroU64>;

    /// ゲストのメモリに `base` から `size` バイトのイメージ `name` を置いた (名前を付けるのに使う)。
    ///
    /// # 契約
    /// - 後: イメージの範囲と名前を覚える (同じ基底なら置き換える) @test(guest_frames_are_named_by_module_and_symbol)
    /// - 変える: self
    ///
    /// 篩型で絞らない: イメージの基底と大きさはゲストの配置に応じた任意の値
    #[flux_rs::spec(fn(&mut Self, &str, u32, u32))]
    fn module(&mut self, name: &str, base: u32, size: u32);

    /// ゲストのアドレス `addr` に名前 `name` の関数がある (DLL の export)。
    ///
    /// # 契約
    /// - 後: アドレスの名前を覚える (同じアドレスなら置き換える) @test(guest_frames_are_named_by_module_and_symbol)
    /// - 変える: self
    ///
    /// 篩型で絞らない: アドレスはゲストの配置に応じた任意の値
    #[flux_rs::spec(fn(&mut Self, u32, &str))]
    fn symbol(&mut self, addr: u32, name: &str);

    /// 仮想の時刻 `at_ns` (kome の時計、ナノ秒) に出来事 `event` があった。
    ///
    /// # 契約
    /// - 後: 出来事を実時間とともに覚える (上限を超えた分は捨てて数える) @test(events_are_kept_in_order_with_both_clocks)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻は仮想の時計の読みで任意の値 (単調は呼び出しをまたぐ性質で篩型に書けない)
    #[flux_rs::spec(fn(&mut Self, u64, Event))]
    fn event(&mut self, at_ns: u64, event: Event);

    /// 翻訳したブロックを一回呼んだ。
    ///
    /// # 契約
    /// - 後: 入口と段ごとに、呼んだ回数・命令の数・返った理由の回数を足す @test(block_runs_are_summed_per_entry_and_tier)
    /// - 変える: self
    fn block(&mut self, run: BlockRun);

    /// API `module!name` の呼び出しの引数と戻り値を記録するか (真を返したら、その呼び出しを一つ数える)。
    ///
    /// # 契約
    /// - 後: 記録する API に当たり、その API の記録した数が上限より少なければ真 (数を一つ増やす) @test(argument_capture_follows_patterns_and_limits)
    /// - 変える: self
    fn wants_args(&mut self, module: &str, name: &str) -> bool;

    /// 実装していない import `module!symbol` がある (`called` なら、呼ばれて実行を止めた)。
    ///
    /// # 契約
    /// - 後: import を覚える (同じものは一つにし、一度でも呼ばれたら呼ばれたとする) @test(missing_imports_are_kept_once)
    /// - 変える: self
    fn missing(&mut self, module: &str, symbol: &str, called: bool);

    /// 実行全体の数 `key` が `value` だった (同じ名前は置き換える)。
    ///
    /// # 契約
    /// - 後: 名前 `key` の数を `value` にする @test(any_profile_is_read_back_as_written)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 実行全体の数は任意の値
    #[flux_rs::spec(fn(&mut Self, &str, u64))]
    fn stat(&mut self, key: &'static str, value: u64);
}

/// 何もしない計測器 (計測しない実行)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Off;

impl Meter for Off {
    fn enter(&mut self, _frame: Frame) -> Open {
        Open::at(0)
    }

    fn leave(&mut self, _open: Open) {}

    /// 篩型で絞らない: 命令の数は実行に応じた任意の値 (何もしない計測器は捨てる)
    #[flux_rs::spec(fn(&mut Self, u64))]
    fn steps(&mut self, _steps: u64) {}

    fn sampling(&self) -> Option<NonZeroU64> {
        None
    }

    /// 篩型で絞らない: 基底と大きさは任意の値 (何もしない計測器は捨てる)
    #[flux_rs::spec(fn(&mut Self, &str, u32, u32))]
    fn module(&mut self, _name: &str, _base: u32, _size: u32) {}

    /// 篩型で絞らない: アドレスは任意の値 (何もしない計測器は捨てる)
    #[flux_rs::spec(fn(&mut Self, u32, &str))]
    fn symbol(&mut self, _addr: u32, _name: &str) {}

    /// 篩型で絞らない: 時刻は任意の値 (何もしない計測器は捨てる)
    #[flux_rs::spec(fn(&mut Self, u64, Event))]
    fn event(&mut self, _at_ns: u64, _event: Event) {}

    fn block(&mut self, _run: BlockRun) {}

    fn wants_args(&mut self, _module: &str, _name: &str) -> bool {
        false
    }

    fn missing(&mut self, _module: &str, _symbol: &str, _called: bool) {}

    /// 篩型で絞らない: 数は任意の値 (何もしない計測器は捨てる)
    #[flux_rs::spec(fn(&mut Self, &str, u64))]
    fn stat(&mut self, _key: &'static str, _value: u64) {}
}

/// 借りた計測器も計測器である。
impl<M: Meter + ?Sized> Meter for &mut M {
    fn enter(&mut self, frame: Frame) -> Open {
        (**self).enter(frame)
    }

    fn leave(&mut self, open: Open) {
        (**self).leave(open);
    }

    /// 篩型で絞らない: 命令の数は実行に応じた任意の値 (借りた計測器へそのまま渡す)
    #[flux_rs::spec(fn(&mut Self, u64))]
    fn steps(&mut self, steps: u64) {
        (**self).steps(steps);
    }

    fn sampling(&self) -> Option<NonZeroU64> {
        (**self).sampling()
    }

    /// 篩型で絞らない: 基底と大きさは任意の値 (借りた計測器へそのまま渡す)
    #[flux_rs::spec(fn(&mut Self, &str, u32, u32))]
    fn module(&mut self, name: &str, base: u32, size: u32) {
        (**self).module(name, base, size);
    }

    /// 篩型で絞らない: アドレスは任意の値 (借りた計測器へそのまま渡す)
    #[flux_rs::spec(fn(&mut Self, u32, &str))]
    fn symbol(&mut self, addr: u32, name: &str) {
        (**self).symbol(addr, name);
    }

    /// 篩型で絞らない: 時刻は任意の値 (借りた計測器へそのまま渡す)
    #[flux_rs::spec(fn(&mut Self, u64, Event))]
    fn event(&mut self, at_ns: u64, event: Event) {
        (**self).event(at_ns, event);
    }

    fn block(&mut self, run: BlockRun) {
        (**self).block(run);
    }

    fn wants_args(&mut self, module: &str, name: &str) -> bool {
        (**self).wants_args(module, name)
    }

    fn missing(&mut self, module: &str, symbol: &str, called: bool) {
        (**self).missing(module, symbol, called);
    }

    /// 篩型で絞らない: 数は任意の値 (借りた計測器へそのまま渡す)
    #[flux_rs::spec(fn(&mut Self, &str, u64))]
    fn stat(&mut self, key: &'static str, value: u64) {
        (**self).stat(key, value);
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_events;
