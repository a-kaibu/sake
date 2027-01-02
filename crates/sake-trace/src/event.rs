//! 記録する出来事と、出来事の相手を選ぶ鍵。

use super::*;

/// I/O 要求の ID の記録の形。kome の ID はここから作れないので、再生は要求を受けたときに
/// 実際の ID と対応づける。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct IoKey {
    /// スロット番号。
    pub slot: u32,
    /// 世代番号。
    pub generation: u32,
    /// 発行した実行インスタンス。
    pub issuer: u64,
}

impl IoKey {
    /// `io` の記録の形。
    ///
    /// # 契約
    /// - 後: 要求 `io` の記録の形 (欄、世代、出した者) @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub const fn of(io: IoId) -> IoKey {
        IoKey { slot: io.slot(), generation: io.generation(), issuer: io.issuer().get() }
    }
}

/// 転送の識別の記録の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TicketKey {
    /// 要求。
    pub io: IoKey,
    /// 要求の中での番号。
    pub part: u32,
}

/// 終端した転送の記録の形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Polled {
    /// 転送。
    pub ticket: TicketKey,
    /// 結果。
    pub outcome: IoOutcome,
    /// 読んだ内容。
    pub data: Vec<u8>,
}

/// ホストとのやり取り一つ。要求とその応答を持つ。
///
/// 記録はこれを並べて持つ (体験版の頭の実行で一千万を超え、wasm32 の記憶は 2 GiB まで) ので、道筋や画面の鍵のような大きな中身は
/// `Box` に置き、一つを [`EVENT_BYTES`] 以内にする。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// [`sake::host::Control::begin`]。
    Begin {
        /// 応答 (実行の識別)。
        instance: u64,
    },
    /// [`sake::host::Control::halted`] が実行を止めると答えた (止めないという答えは記録しない)。
    Halted,
    /// [`sake::host::Storage::open`]。
    Open {
        /// 道筋。
        path: Box<HostPath>,
        /// 開き方。
        how: OpenHow,
        /// 応答。
        result: Result<Opened, StorageError>,
    },
    /// [`sake::host::Storage::change`]。
    Change {
        /// 道筋。
        path: Box<HostPath>,
        /// 変更。
        change: Change,
        /// 応答。
        result: Result<(), StorageError>,
    },
    /// [`sake::host::Storage::relocate`]。
    Relocate {
        /// 元の道筋。
        from: Box<HostPath>,
        /// 先の道筋。
        to: Box<HostPath>,
        /// 移すか写すか。
        how: Relocation,
        /// 応答。
        result: Result<u64, StorageError>,
    },
    /// [`sake::host::Namespace::link`]。
    Link {
        /// 元の道筋。
        existing: Box<HostPath>,
        /// 足す名前の道筋。
        name: Box<HostPath>,
        /// 応答。
        result: Result<(), StorageError>,
    },
    /// [`sake::host::Namespace::identify`]。
    Identify {
        /// 道筋。
        path: Box<HostPath>,
        /// 応答。
        result: Result<Option<FileIdentity>, StorageError>,
    },
    /// [`sake::host::Storage::list`]。
    List {
        /// 道筋。
        path: Box<HostPath>,
        /// 応答。
        result: Result<Vec<Listed>, StorageError>,
    },
    /// [`sake::host::Storage::close`]。
    Close {
        /// ファイル。
        file: FileToken,
    },
    /// [`sake::host::Storage::submit`]。
    Submit {
        /// 転送。
        ticket: TicketKey,
        /// 内容。
        transfer: Box<Transfer>,
        /// 時刻。
        now: Instant,
    },
    /// [`sake::host::Storage::cancel`]。
    Cancel {
        /// 要求。
        io: IoKey,
        /// 時刻。
        now: Instant,
    },
    /// [`sake::host::Storage::poll`]。
    Poll {
        /// 時刻。
        now: Instant,
        /// 応答。
        finished: Option<Box<Polled>>,
    },
    /// [`sake::host::Storage::next_ready`]。
    NextReady {
        /// 応答。
        ready: Ready,
    },
    /// [`sake::host::Storage::await_ready`]。
    Await {
        /// 待つ限り。
        until: Option<Instant>,
    },
    /// [`sake::host::Clock::now`]。
    Now {
        /// 応答。
        at: Instant,
    },
    /// [`sake::host::Clock::wall`]。
    Wall {
        /// 応答。
        at: WallClock,
    },
    /// [`sake::host::Clock::sleep_until`]。
    Sleep {
        /// 時刻。
        at: Instant,
    },
    /// [`sake::host::Clock::ran`]。
    Ran {
        /// した仕事。
        work: Work,
    },
    /// [`sake::host::Input::input`]。
    Input {
        /// 時刻。
        now: Instant,
        /// 応答。
        event: Option<InputEvent>,
    },
    /// [`sake::host::Input::next_input`]。
    NextInput {
        /// 応答。
        at: Option<Instant>,
    },
    /// [`sake::host::Console::write`]。
    Write {
        /// 出力先。
        stream: Stream,
        /// 内容。
        bytes: Vec<u8>,
        /// 応答。
        result: Result<Written, StorageError>,
    },
    /// [`sake::host::Screen::frame`]。
    Frame(Box<FrameKey>),
    /// 見せた枠。
    Border(Box<FrameKey>),
    /// [`sake::host::Speaker::sound`]。
    Sound(Box<SoundKey>),
    /// [`sake::host::Browser::page`]。
    Page(Box<PageKey>),
}

/// [`Event`] 一つの大きさの上限 (バイト)。
pub const EVENT_BYTES: usize = 48;

const _: () = assert!(size_of::<Event>() <= EVENT_BYTES);
