//! sake-meter: プロファイラーの計測点と記録器。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | (ここ) | 枠の種類 ([`Frame`])、計測器の約束 ([`Meter`])、何もしない計測器 ([`Off`]) |
//! | [`recorder`] | 枠の入れ子を木に集める記録器 (時間・入った回数・ゲストの命令・確保) |
//! | [`profile`] | 集めた木の書き出しと読み込み (`sake-prof 1` の形式) |
//!
//! 計測点は、実行統括 (crates/sake/src/run.rs) と翻訳の統括 (sake-wasm の `dispatch`) が置く。
//! 時計と確保の数えは使う側 (sake-prof のコマンド、sake-node) が [`recorder::Clock`] と
//! [`recorder::Allocs`] として与える。この crate は実時間を読まず、ホストに触れない。
//!
//! 計測をしない実行は [`Off`] を渡す。[`Off`] は何も覚えないので、計測点は実行の結果を変えない
//! (crates/sake/tests/profile.rs が、計測した実行と計測しない実行の結果が同じことを確かめる)。

pub mod profile;
pub mod recorder;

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
    /// 参照実行器で命令を実行する (冷たい入口、翻訳できない命令、周の入口への戻り)。
    Interpret,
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
    pub const ALL: [Phase; 21] = [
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
        Phase::Interpret,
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
    /// - 前: なし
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
            Phase::Interpret => "参照実行器",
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
    pub const ALL: [Gate; 8] = [Gate::ThreadReturn, Gate::CallbackReturn, Gate::WaveService, Gate::TimerService, Gate::Attach, Gate::Exception, Gate::Missing, Gate::Unknown];

    /// 書き出しに使う名前。
    ///
    /// # 契約
    /// - 前: なし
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
    /// - 前: なし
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
    /// - 前: なし
    /// - 後: 開いた後の入れ子の深さが `depth` の札 @test(an_unclosed_frame_is_closed_by_its_parent_and_counted)
    pub const fn at(depth: usize) -> Open {
        Open { depth }
    }

    /// 開いた後の入れ子の深さ。
    ///
    /// # 契約
    /// - 前: なし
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
    /// - 前: なし
    /// - 後: 今の枠の内側に `frame` を開き、その札を返す @test(nested_frames_add_up_to_their_parent)
    /// - 変える: self
    fn enter(&mut self, frame: Frame) -> Open;

    /// 札 `open` の枠を閉じる。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `open` の枠と、その内側で閉じていない枠を閉じる。内側に閉じていない枠があったか、既に閉じた札なら閉じ忘れに数える @test(an_unclosed_frame_is_closed_by_its_parent_and_counted)
    /// - 変える: self
    fn leave(&mut self, open: Open);

    /// 今の枠でゲストの命令を `steps` 個実行した。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 今の枠の命令の数に `steps` を足す @test(steps_land_on_the_innermost_frame)
    /// - 変える: self
    fn steps(&mut self, steps: u64);

    /// ゲストの呼び出しの連なりの標本を取る間隔 (命令の数)。取らないなら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 標本を取る命令の間隔。取らないなら `None` @test(steps_land_on_the_innermost_frame)
    fn sampling(&self) -> Option<NonZeroU64>;

    /// ゲストのメモリに `base` から `size` バイトのイメージ `name` を置いた (名前を付けるのに使う)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: イメージの範囲と名前を覚える (同じ基底なら置き換える) @test(guest_frames_are_named_by_module_and_symbol)
    /// - 変える: self
    fn module(&mut self, name: &str, base: u32, size: u32);

    /// ゲストのアドレス `addr` に名前 `name` の関数がある (DLL の export)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: アドレスの名前を覚える (同じアドレスなら置き換える) @test(guest_frames_are_named_by_module_and_symbol)
    /// - 変える: self
    fn symbol(&mut self, addr: u32, name: &str);
}

/// 何もしない計測器 (計測しない実行)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Off;

impl Meter for Off {
    fn enter(&mut self, _frame: Frame) -> Open {
        Open::at(0)
    }

    fn leave(&mut self, _open: Open) {}

    fn steps(&mut self, _steps: u64) {}

    fn sampling(&self) -> Option<NonZeroU64> {
        None
    }

    fn module(&mut self, _name: &str, _base: u32, _size: u32) {}

    fn symbol(&mut self, _addr: u32, _name: &str) {}
}

/// 借りた計測器も計測器である。
impl<M: Meter + ?Sized> Meter for &mut M {
    fn enter(&mut self, frame: Frame) -> Open {
        (**self).enter(frame)
    }

    fn leave(&mut self, open: Open) {
        (**self).leave(open);
    }

    fn steps(&mut self, steps: u64) {
        (**self).steps(steps);
    }

    fn sampling(&self) -> Option<NonZeroU64> {
        (**self).sampling()
    }

    fn module(&mut self, name: &str, base: u32, size: u32) {
        (**self).module(name, base, size);
    }

    fn symbol(&mut self, addr: u32, name: &str) {
        (**self).symbol(addr, name);
    }
}

#[cfg(test)]
mod tests;
