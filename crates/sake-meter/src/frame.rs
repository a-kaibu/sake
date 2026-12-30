//! 測る所の名前: 段・関門・kome の呼び出し・ゲストの関数。

use super::*;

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
