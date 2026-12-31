//! 段階のある JPEG を上の行から解読するとき、ファイルのどこまで要るか。
//!
//! Windows の読み手は一度ファイルを終わりまで読み、先頭へ戻って、要る行まで読み足す。行が解読できるのは、前の走査が全部と、最後の
//! 走査がその MCU の行まで届いたとき (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。最後の走査の MCU の行ごとの
//! 終わりの位置は、libjpeg のビットの読み方で求める。交流の係数を詰める走査の読むビット数は、前の走査で 0 でなくなった係数で
//! 決まるので、ブロックごとにその印を持つ。

use sake_save::Save;

use super::{Shrink, Stop};
use crate::file::jpeg::consume::Reached;

#[cfg(test)]
mod tests;
mod walk;
mod decode;

use decode::planned;
use walk::whole;

/// JPEG の読み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Planned {
    /// 段階の無い絵か、他の作り。上から順に [`super::Consumed`] で解読する。
    Sequential,
    /// 段階のある絵で、終わりの印がまだ届いていない。
    More,
    /// 読む順を測っていない段階のある絵。
    Unmeasured,
    /// 段階のある絵の、行ごとに要る所。
    Progressive(Plan),
}

/// 段階のある絵の、行ごとに要る所。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Plan {
    /// 最後の走査の MCU の行ごとの、解読に要るファイルの先頭からのバイト数。
    ends: Vec<u64>,
    /// 絵の高さ。
    height: u32,
    /// MCU の縦の画素の数。
    side: u32,
    /// 色の縦が半分で、前後の行を見る。
    context: bool,
}

impl Plan {
    /// 先頭から `have` バイトで解読できる MCU の行の数。
    fn done(&self, have: usize) -> u32 {
        counted(self.ends.iter().take_while(|&&end| usize::try_from(end).is_ok_and(|end| end <= have)).count())
    }

    /// 元の大きさで解読するとき、先頭から `have` バイトで上から `rows` 行が解読できるか。縮めた解読は測っていない。
    ///
    /// # 契約
    /// - 後: 届けば `Ready`、足りなければ `More`、縮めた解読は `Unmeasured` @test(sake_image::file::jpeg::consume::progressive::tests::rows_need_the_last_scan_down_to_them)
    #[must_use]
    pub fn advance(&self, have: usize, rows: u32, shrink: Shrink) -> Reached {
        if shrink != Shrink::Whole {
            return Reached::Unmeasured;
        }
        let rows = rows.min(self.height);
        let units = counted(self.ends.len());
        let wanted = if rows == 0 {
            0
        } else if self.context {
            (rows.saturating_add(1) / 16).saturating_add(1).min(units)
        } else {
            rows.div_ceil(self.side)
        };
        if self.done(have) >= wanted { Reached::Ready } else { Reached::More }
    }

    /// 先頭から `have` バイトで解読できる、上からの行の数。
    ///
    /// # 契約
    /// - 後: 前後の行を見る絵は、次の MCU の行が無い下の 2 行を数えない @test(sake_image::file::jpeg::consume::progressive::tests::rows_need_the_last_scan_down_to_them)
    #[must_use]
    pub fn ready(&self, have: usize) -> u32 {
        let done = self.done(have);
        if done >= counted(self.ends.len()) {
            self.height
        } else if self.context {
            done.saturating_mul(self.side).saturating_sub(2)
        } else {
            done.saturating_mul(self.side)
        }
    }

    /// ファイルの先頭 `data` の JPEG の読み方。
    ///
    /// # 契約
    /// - 拒む: 最後の走査が輝度の交流でない絵、再開の印のある段階のある絵、測っていない細かさは `Unmeasured` @test(sake_image::file::jpeg::consume::progressive::tests::sequential_and_cut_files_are_told_apart)
    /// - 後: 段階のある絵は終わりの印まで届けば行ごとの位置 @test(sake_image::file::jpeg::consume::progressive::tests::sequential_and_cut_files_are_told_apart) @test(sake_image::file::jpeg::consume::progressive::tests::rows_need_the_last_scan_down_to_them)
    #[must_use]
    pub fn of(data: &[u8]) -> Planned {
        match whole(data) {
            Ok(None) => Planned::Sequential,
            Ok(Some(whole)) => match planned(data, &whole) {
                Ok(plan) => Planned::Progressive(plan),
                Err(Stop::More | Stop::Cut | Stop::Unmeasured) => Planned::Unmeasured,
            },
            Err(Stop::More) => Planned::More,
            Err(Stop::Unmeasured | Stop::Cut) => Planned::Unmeasured,
        }
    }
}

/// 数 `count`。u32 に入らない数は上限。
fn counted(count: usize) -> u32 {
    match u32::try_from(count) {
        Ok(count) => count,
        Err(core::num::TryFromIntError { .. }) => u32::MAX,
    }
}
