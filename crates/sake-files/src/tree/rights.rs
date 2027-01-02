//! 権限の 9 ビットから決まる、できること。

use super::SEARCH;
use crate::Identity;

/// 対応のある持ち主のものの許しを、名前空間の権限 (`CAP_DAC_OVERRIDE`) で越えられるか。
///
/// # 契約
/// - 後: 実行のできない通常のファイルの実行だけは越えられない @test(sake-linux::native processes_behave_like_linux)
#[flux_rs::spec(fn(bool, u16, u16) -> bool)]
pub(crate) const fn overrides(directory: bool, mode: u16, want: u16) -> bool {
    directory || want & SEARCH == 0 || mode & 0o111 != 0
}

/// 権限 `mode` と持ち主 `owner` のものに `who` のできること。
///
/// # 契約
/// - 後: 持ち主、グループ、残りのうち、初めに当てはまる三ビット @kani(the_first_class_that_fits_decides)
pub(crate) const fn granted(mode: u16, owner: Identity, who: Identity) -> u16 {
    let class = if owner.user == who.user {
        mode >> 6
    } else if owner.group == who.group {
        mode >> 3
    } else {
        mode
    };
    class & 7
}
