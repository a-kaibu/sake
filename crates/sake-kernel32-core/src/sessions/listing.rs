//! `WTSEnumerateSessions` が返す一覧の形。

use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::word::Word;

use super::{Session, words};

/// `WTSEnumerateSessions` が入れ物に書くもの。
#[derive(Clone, Copy, Debug)]
pub struct Listing {
    /// 入れ物の番地。
    pub base: u32,
    /// 名前の形。
    pub form: Encoding,
    /// 番地の欄の幅。
    pub width: Word,
}

impl Listing {
    /// 一覧のセッションの数。
    pub const COUNT: u32 = 2;

    /// 番地 `base` の入れ物の中身: WTS_SESSION_INFO (番号、名前の番地、状態) の並びと、続けて名前。
    ///
    /// # 契約
    /// - 後: 名前の番地は入れ物の中の、その名前の始まり
    #[must_use]
    pub fn bytes(self) -> Vec<u8> {
        let sessions = [Session::Services, Session::Console];
        // x64 の WTS_SESSION_INFO は番地を 8 バイトの境に置くので、番号と状態の後ろに 4 バイトの隙間がある (24 バイト)。
        let entry: usize = match self.width {
            Word::Narrow => 12,
            Word::Wide => 24,
        };
        let head = sessions.len().saturating_mul(entry);
        let mut names = Vec::new();
        let mut entries = Vec::new();
        for session in sessions {
            let at = sake_num::len32(head.saturating_add(names.len())).absent(Absent::PastEnd, 0);
            let name = self.base.wrapping_add(at);
            entries.extend(match self.width {
                Word::Narrow => words(&[session.id(), name, session.state()]),
                Word::Wide => words(&[session.id(), 0, name, 0, session.state(), 0]),
            });
            names.extend(self.form.spelled(session.station()));
        }
        entries.extend(names);
        entries
    }
}
