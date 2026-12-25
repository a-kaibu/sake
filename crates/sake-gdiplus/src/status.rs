//! GDI+ の関数の戻り値 (`Status`) をゲストへの答えにする。

pub(crate) use sake_gdiplus_rules::status::Status;

use sake::win::Reply;

/// 番号を返す答え。
pub(crate) trait Answer {
    /// ゲストに返す答え。
    fn reply(self) -> Reply;
}

impl Answer for Status {
    fn reply(self) -> Reply {
        Reply::Return(self.code())
    }
}
