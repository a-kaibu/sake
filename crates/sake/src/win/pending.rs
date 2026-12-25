//! スレッドが止まっている理由と、待ちが解けてから答えるのに要るもの。

use sake_save::Save;
use kome::IoId;

use super::error::WinError;
use super::kernel32::notice::Notice;
use super::{kernel32, user32};
use crate::end::Exception;
use crate::guest::Va;
use crate::svc::files::FileKey;

/// 進行中の転送の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Direction {
    /// ゲストへ読み込む。
    #[save(1)]
    Read {
        /// 読み込む先。
        #[save(1)]
        buffer: Va,
    },
    /// ゲストの内容を書き出す。
    #[save(2)]
    Write,
    /// ファイルの長さを変える (SetEndOfFile)。転送量を書く先は無い。
    #[save(3)]
    Resize {
        /// 新しい長さ。
        #[save(1)]
        len: u64,
    },
}

/// ローダの錠が空いてから続ける所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum LoaderResume {
    /// 呼ばれた入口から同じ処理をやり直す (錠に入る前に何も変えていない)。
    #[save(1)]
    Entry,
    /// FLS の後始末を終えたスレッドを、この終了コードで終える続き。
    #[save(2)]
    EndThread(#[save(1)] u32),
}

/// スレッドが止まっている理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pending {
    /// `WaitForSingleObject` の待機。
    #[save(1)]
    Wait,
    /// `Sleep`・`SleepEx` の待機。期限で解けて 0 を返す。
    #[save(2)]
    Sleep,
    /// mutex の待機。合図を取れば持ち主になる。
    #[save(3)]
    Mutex {
        /// 待っている mutex。
        #[save(1)]
        key: kernel32::mutex::MutexKey,
    },
    /// `WaitForMultipleObjects` の待機 (続きは [`kernel32::Kernel32::many_waits`])。
    #[save(4)]
    Many,
    /// クリティカルセクションの待機。起こされたら入り直す。
    #[save(5)]
    Section {
        /// 待っているクリティカルセクション。
        #[save(1)]
        cs: u32,
    },
    /// パイプの相手の端を待つスレッド ([`kernel32::pipe`])。
    #[save(6)]
    Pipe {
        /// 答えを書く所。
        #[save(1)]
        outs: kernel32::pipe::Outs,
        /// 読み書きの OVERLAPPED の結果を書く所 (イベントは待つ間保持する)。
        #[save(2)]
        notice: Option<Notice>,
    },
    /// ファイルの範囲の錠が外れるのを待つスレッド ([`kernel32::lockex`])。
    #[save(7)]
    FileLock {
        /// OVERLAPPED の結果を書く所 (イベントは待つ間保持する)。
        #[save(1)]
        notice: Notice,
    },
    /// 番地ごとの列で待つスレッド ([`kernel32::park`])。起こされるか時間切れで解ける。
    #[save(8)]
    Park {
        /// 待っている語の番地。
        #[save(1)]
        address: u32,
        /// 列が空になれば 0 にする語のビット。
        #[save(2)]
        mark: u32,
    },
    /// 完了ポートの知らせの待機。知らせを渡されるか、ポートが閉じるか、時間切れで解ける。
    #[save(9)]
    Port {
        /// 待っているポート。
        #[save(1)]
        port: kernel32::ports::PortKey,
        /// 受けたものを書く場所。
        #[save(2)]
        want: kernel32::ports::Want,
    },
    /// 位置を渡す読み書き (続きは [`kernel32::Kernel32::overlaps`])。
    #[save(10)]
    Overlapped {
        /// kome の要求。
        #[save(1)]
        io: IoId,
    },
    /// ローダの錠の待機。
    #[save(11)]
    Loader {
        /// 錠が空いてから続ける所。
        #[save(1)]
        resume: LoaderResume,
    },
    /// 葉の DLL の裏のスレッド (音の出力装置の通知・マルチメディアの時計) の待機 (続きは [`super::leaf::Hooks::serve`])。起こす印か次の期限で解ける。
    #[save(12)]
    Service,
    /// 別のスレッドのウィンドウへ送った SendMessageA の答えの待機 ([`user32::sent`])。受け手が手続きから戻るか終わると解ける。
    #[save(13)]
    Reply,
    /// 別のスレッドのウィンドウへ列の段が送ったメッセージの答えの待機 ([`user32::sent::send_step`])。解けると、答えを確かめて列の
    /// 次の段へ進む。
    #[save(14)]
    StepReply,
    /// 別のスレッドのウィンドウの題名を読む GetWindowTextA の答えの待機 ([`user32::wintext::other`])。解けると題名を呼ぶ側の入れ物へ写す。
    #[save(15)]
    Text(#[save(1)] user32::wintext::other::Text),
    /// MsgWaitForMultipleObjects と WaitMessage の待機 (続きは [`user32::User::msgwaits`])。対象か列の合図か期限で解け、確かめ直す。
    #[save(16)]
    MsgWait,
    /// 葉の DLL の待機 (続きは [`super::leaf::Waits`])。
    #[save(17)]
    Leaf(#[save(1)] super::api::Dll),
    /// GetMessageA の待機。列に何か入るか、次のタイマの期限で解け、取り出し直す。
    #[save(18)]
    Message {
        /// 取り出したメッセージの渡し先。
        #[save(1)]
        out: user32::retrieve::Out,
        /// 取り出すメッセージの選び方。
        #[save(2)]
        filter: user32::Filter,
    },
    /// 同期の読み書き。
    #[save(19)]
    Transfer {
        /// kome の要求。
        #[save(1)]
        io: IoId,
        /// 向き。
        #[save(2)]
        direction: Direction,
        /// 対象がファイルなら、そのファイル。
        #[save(3)]
        file: Option<FileKey>,
        /// 転送したバイト数と、結果の伝え方。
        #[save(4)]
        progress: super::report::Progress,
        /// 終端したときに決まった、ゲストへ返すエラー。
        #[save(5)]
        error: Option<WinError>,
        /// 終端したときに決まった、ゲストの中で起こす例外。
        #[save(6)]
        fault: Option<Exception>,
        /// 終端したか。
        #[save(7)]
        settled: bool,
    },
    /// ファイル全体の読み込み ([`Whole`] の関数)。終端したら中身で答える。
    #[save(20)]
    Whole {
        /// kome の要求。
        #[save(1)]
        io: IoId,
        /// 読んでいるファイル (答えたら閉じる)。
        #[save(2)]
        file: FileKey,
        /// 読み終えたら答える関数の種類。
        #[save(3)]
        reader: Whole,
        /// 終端したときに決まった答え。
        #[save(4)]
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
            | Pending::Service
            | Pending::Reply
            | Pending::StepReply
            | Pending::Text(_)
            | Pending::MsgWait
            | Pending::Leaf(_)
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Whole {
    /// 初期化ファイル (GetPrivateProfileStringA・GetPrivateProfileIntA、kernel32 の profile_reads)。
    #[save(1)]
    Profile,
    /// ファイルを裏にする写像の中身 (CreateFileMappingA・CreateFileMappingW、kernel32 の section_reads)。ファイルはゲストのもの。
    #[save(2)]
    Section,
    /// ファイルのフォントの登録 (AddFontResourceExA・AddFontResourceExW、gdi32 の font_reads)。
    #[save(3)]
    FontFile,
    /// 葉の DLL のファイル (GdipPrivateAddFontFile など、続きは [`super::leaf::Reads`])。
    #[save(4)]
    Leaf(#[save(1)] super::api::Dll),
    /// ファイルのカーソル (LoadCursorFromFileA)。
    #[save(5)]
    CursorFile,
    /// 実行中に読み込むゲストの DLL (LoadLibraryA など、kernel32 の loader)。待ちが解けた後で続きを決める。
    #[save(6)]
    Library,
    /// 子のプロセスの実行ファイル (CreateProcessA、kernel32 の launches)。
    #[save(7)]
    Image,
}

/// 決まった答え: 戻り値と最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Answered {
    /// 戻り値。
    #[save(1)]
    pub value: u32,
    /// 最後のエラー。
    #[save(2)]
    pub error: WinError,
}

#[cfg(test)]
mod tests;
