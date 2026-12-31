//! 関数の中で呼び手の手続き (呼び返しや足した駆動部) を呼ぶ頼み。

use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask};

use crate::answers::NOERROR;
use crate::script::{NOTIFY, Whom};
use crate::state::handles::Handles;

/// 全てのプロセスの駆動部がこの数あれば、並びを確かめるたびに入れ替わる。
pub const MOST_GLOBALS: usize = 2;

/// 手続きを呼ぶか、最後のエラーを 0 にする頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Visit {
    /// 最後のエラーを 0 にする。答えは使わない。
    Quiet,
    /// 手続き `procedure` を引数 `args` で呼び、戻り値を聞く。
    Call {
        /// 手続きの番地。
        procedure: u32,
        /// 引数 (左から)。
        args: Vec<u64>,
    },
}

impl Ask for Visit {
    type Reply = u32;
}

/// 駆動部 `whom` へ、並びが変わったことの知らせ。
pub(crate) fn notify(whom: Whom) -> Visit {
    Visit::Call { procedure: whom.procedure, args: [whom.instance, whom.module, NOTIFY, 0, 0].map(u64::from).to_vec() }
}

/// 並びを確かめる。全てのプロセスの駆動部が二つあれば入れ替えて、知らせる全ての駆動部を並びの順に返す。
pub(crate) fn refresh(handles: &mut Handles) -> Option<Vec<Whom>> {
    if handles.globals.len() < MOST_GLOBALS {
        return None;
    }
    handles.globals.reverse();
    Some(handles.everyone())
}

/// 列挙を終えた答え。
pub(crate) const fn finished() -> Answer {
    Answer::fail(WinError::SUCCESS, NOERROR)
}
