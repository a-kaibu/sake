//! Linux の実行が終わった理由と、その答え方。

use sake_files::Failure;
use sake_linux::end::End;
use sake_x11::Unsupported;

/// 実行が終わった理由。
#[derive(Debug)]
pub(crate) enum Ended {
    /// プロセスが全て終わったか、sake の扱わないものに当たった。
    Guest(End),
    /// X サーバーが扱わない要求。
    Display(Unsupported),
    /// アクセシビリティのバスが扱わない使い方。
    Accessibility(sake_atspi::Stopped),
    /// ホストの相手の口が失敗した。
    Socket(Failure),
}

impl Ended {
    /// shell と同じ終了コードの値。
    pub(super) const fn byte(&self) -> u8 {
        match self {
            Ended::Guest(End::Exited(code)) => *code,
            Ended::Guest(End::Signaled(signal)) => signal.number().saturating_add(128),
            Ended::Guest(End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_)) | Ended::Display(_) | Ended::Accessibility(_) | Ended::Socket(_) => crate::NOT_EXITED,
        }
    }

    /// 終わり方の一行。
    pub(super) fn line(&self) -> String {
        match self {
            Ended::Guest(End::Exited(code)) => format!("exited {code}"),
            Ended::Guest(end @ (End::Signaled(_) | End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_))) => format!("stopped {end:?}"),
            Ended::Display(what) => format!("stopped X サーバーが扱わない要求: {what:?}"),
            Ended::Accessibility(stopped) => format!("stopped アクセシビリティのバスが扱わない使い方: {stopped:?}"),
            Ended::Socket(failure) => format!("stopped sake の中の口の失敗: {failure:?}"),
        }
    }
}
