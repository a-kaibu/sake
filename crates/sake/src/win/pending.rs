//! スレッドが止まっている理由と、待ちが解けてから答えるのに要るもの。

use kome::IoId;

use super::error::WinError;
use super::kernel32::notice::Notice;
use super::{kernel32, user32};
use crate::end::Exception;
use crate::guest::Va;
use crate::svc::files::FileKey;

/// 進行中の転送の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// ゲストへ読み込む。
    Read {
        /// 読み込む先。
        buffer: Va,
    },
    /// ゲストの内容を書き出す。
    Write,
    /// ファイルの長さを変える (SetEndOfFile)。転送量を書く先は無い。
    Resize {
        /// 新しい長さ。
        len: u64,
    },
}

/// ローダの錠が空いてから続ける所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoaderResume {
    /// 呼ばれた入口から同じ処理をやり直す (錠に入る前に何も変えていない)。
    Entry,
    /// FLS の後始末を終えたスレッドを、この終了コードで終える続き。
    EndThread(u32),
}

/// スレッドが止まっている理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    /// `WaitForSingleObject` の待機。
    Wait,
    /// `Sleep`・`SleepEx` の待機。期限で解けて 0 を返す。
    Sleep,
    /// mutex の待機。合図を取れば持ち主になる。
    Mutex {
        /// 待っている mutex。
        key: kernel32::mutex::MutexKey,
    },
    /// `WaitForMultipleObjects` の待機 (続きは [`kernel32::Kernel32::many_waits`])。
    Many,
    /// クリティカルセクションの待機。起こされたら入り直す。
    Section {
        /// 待っているクリティカルセクション。
        cs: u32,
    },
    /// パイプの相手の端を待つスレッド ([`kernel32::pipe`])。
    Pipe {
        /// 答えを書く所。
        outs: kernel32::pipe::Outs,
        /// 読み書きの OVERLAPPED の結果を書く所 (イベントは待つ間保持する)。
        notice: Option<Notice>,
    },
    /// ファイルの範囲の錠が外れるのを待つスレッド ([`kernel32::lockex`])。
    FileLock {
        /// OVERLAPPED の結果を書く所 (イベントは待つ間保持する)。
        notice: Notice,
    },
    /// 番地ごとの列で待つスレッド ([`kernel32::park`])。起こされるか時間切れで解ける。
    Park {
        /// 待っている語の番地。
        address: u32,
        /// 列が空になれば 0 にする語のビット。
        mark: u32,
    },
    /// 完了ポートの知らせの待機。知らせを渡されるか、ポートが閉じるか、時間切れで解ける。
    Port {
        /// 待っているポート。
        port: kernel32::ports::PortKey,
        /// 受けたものを書く場所。
        want: kernel32::ports::Want,
    },
    /// 位置を渡す読み書き (続きは [`kernel32::Kernel32::overlaps`])。
    Overlapped {
        /// kome の要求。
        io: IoId,
    },
    /// ローダの錠の待機。
    Loader {
        /// 錠が空いてから続ける所。
        resume: LoaderResume,
    },
    /// 音の出力装置の通知のスレッドの待機。装置の知らせか次のバッファの返る時刻で解ける。
    Wave,
    /// MCI の WAVE の装置の再生の終わりの待機 (play の wait、続きは [`super::winmm::Winmm::decks`])。終わるか止まると解ける。
    Played,
    /// マルチメディアの時計のスレッドの待機。時計が作られるか次の期限で解ける。
    Timer,
    /// 別のスレッドのウィンドウへ送った SendMessageA の答えの待機 ([`user32::sent`])。受け手が手続きから戻るか終わると解ける。
    Reply,
    /// 別のスレッドのウィンドウへ列の段が送ったメッセージの答えの待機 ([`user32::sent::send_step`])。解けると、答えを確かめて列の
    /// 次の段へ進む。
    StepReply,
    /// 別のスレッドのウィンドウの題名を読む GetWindowTextA の答えの待機 ([`user32::wintext::other`])。解けると題名を呼ぶ側の入れ物へ写す。
    Text(user32::wintext::other::Text),
    /// MsgWaitForMultipleObjects と WaitMessage の待機 (続きは [`user32::User::msgwaits`])。対象か列の合図か期限で解け、確かめ直す。
    MsgWait,
    /// 音楽の終わりの待機 (IMediaEvent::WaitForCompletion)。終わりの時刻か期限で解ける。
    Completion {
        /// 待っているフィルタグラフのポインタ。
        graph: u32,
        /// 出来事の番号を書く先。
        code: Va,
        /// この時刻より後に解ければ、列に残るものの後始末をする (時計の終わりを越えるなら無し)。
        peeks: Option<kome::Instant>,
    },
    /// GetMessageA の待機。列に何か入るか、次のタイマの期限で解け、取り出し直す。
    Message {
        /// 取り出したメッセージの渡し先。
        out: user32::retrieve::Out,
        /// 取り出すメッセージの選び方。
        filter: user32::Filter,
    },
    /// 同期の読み書き。
    Transfer {
        /// kome の要求。
        io: IoId,
        /// 向き。
        direction: Direction,
        /// 対象がファイルなら、そのファイル。
        file: Option<FileKey>,
        /// 転送したバイト数と、結果の伝え方。
        progress: super::report::Progress,
        /// 終端したときに決まった、ゲストへ返すエラー。
        error: Option<WinError>,
        /// 終端したときに決まった、ゲストの中で起こす例外。
        fault: Option<Exception>,
        /// 終端したか。
        settled: bool,
    },
    /// ファイル全体の読み込み ([`Whole`] の関数)。終端したら中身で答える。
    Whole {
        /// kome の要求。
        io: IoId,
        /// 読んでいるファイル (答えたら閉じる)。
        file: FileKey,
        /// 読み終えたら答える関数の種類。
        reader: Whole,
        /// 終端したときに決まった答え。
        answer: Option<Answered>,
    },
}

impl Pending {
    /// 待つ間保持しているイベント (済めばシグナルにしてから放す OVERLAPPED のもの)。
    ///
    /// # 契約
    /// - 拒む: 保持していなければ `None`
    /// - 後: 済んでいない錠かパイプの OVERLAPPED のイベント @test(sake::guests overlapedge::the_default_host_matches_windows)
    pub(in crate::win) fn held_event(self) -> Option<kome::ObjectId> {
        match self {
            Pending::FileLock { notice } => notice.event,
            Pending::Pipe { notice, .. } => notice?.event,
            Pending::Wait
            | Pending::Sleep
            | Pending::Mutex { .. }
            | Pending::Many
            | Pending::Section { .. }
            | Pending::Park { .. }
            | Pending::Port { .. }
            | Pending::Overlapped { .. }
            | Pending::Loader { .. }
            | Pending::Wave
            | Pending::Played
            | Pending::Timer
            | Pending::Reply
            | Pending::StepReply
            | Pending::Text(_)
            | Pending::MsgWait
            | Pending::Completion { .. }
            | Pending::Message { .. }
            | Pending::Transfer { .. }
            | Pending::Whole { .. } => None,
        }
    }

    /// 完了ポートの知らせを受けて動いているスレッドが、この待ちの間は動いている数から外れるか。
    ///
    /// # 契約
    /// - 後: ポートの知らせの待ち (求めた時に外してある) と、記憶域の転送の待ち (中身が記憶にあるファイルの読み書きは Windows ではスレッドを止めない) は偽、他は真 @test(sake::guests iocp::the_default_host_matches_windows)
    pub(in crate::win) const fn leaves_port(self) -> bool {
        !matches!(self, Pending::Port { .. } | Pending::Overlapped { .. } | Pending::Transfer { .. } | Pending::Whole { .. })
    }
}

/// ファイル全体を読み終えてから答える関数の種類 (問い合わせはそれぞれの DLL の表に要求の番号で覚える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whole {
    /// 初期化ファイル (GetPrivateProfileStringA・GetPrivateProfileIntA、kernel32 の profile_reads)。
    Profile,
    /// ファイルを裏にする写像の中身 (CreateFileMappingA・CreateFileMappingW、kernel32 の section_reads)。ファイルはゲストのもの。
    Section,
    /// ファイルのフォントの登録 (AddFontResourceExA・AddFontResourceExW、gdi32 の font_reads)。
    FontFile,
    /// 葉の DLL のファイル (GdipPrivateAddFontFile など、続きは [`super::leaf::Reads`])。
    Leaf(super::api::Dll),
    /// ファイルのカーソル (LoadCursorFromFileA)。
    CursorFile,
    /// 実行中に読み込むゲストの DLL (LoadLibraryA など、kernel32 の loader)。待ちが解けた後で続きを決める。
    Library,
    /// 音楽のファイル (IGraphBuilder::RenderFile、quartz の songs)。
    Song,
    /// 動画のファイル (mciSendCommandA の MCI_OPEN、winmm の movies)。
    Movie,
    /// MCI の WAVE の装置のファイル (mciSendCommandA・mciSendStringA など、winmm の decks)。待ちが解けた後で続きを決める。
    Wave,
    /// 実行ファイル自身でないファイルの版の情報 (GetFileVersionInfoSizeA など、version の reads)。
    VersionInfo,
    /// 絵のファイル (IWICStream::InitializeFromFilename など、windowscodecs の reads)。読み終えても開いておく。
    Picture,
    /// 子のプロセスの実行ファイル (CreateProcessA、kernel32 の launches)。
    Image,
}

/// 決まった答え: 戻り値と最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answered {
    /// 戻り値。
    pub value: u32,
    /// 最後のエラー。
    pub error: WinError,
}
