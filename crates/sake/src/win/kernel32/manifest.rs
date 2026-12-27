//! 実行ファイルの manifest (番号 1 の RT_MANIFEST) が求めるコモンコントロールの版。版 6 を求めると、読み込まれる comctl32 と
//! user32 のシステムのクラスが替わる (guest/flatsb.golden・guest/stdctl.golden)。

use sake_save::Save;


/// manifest の求めるコモンコントロール。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct CommonControls {
    /// 版 6 を求めるか。言語が二つ以上あれば、初めの言語の求めるもの。
    #[save(1)]
    pub version6: bool,
    /// Windows で測った形か: 言語は一つで、コモンコントロールの名前があれば版 6。
    #[save(2)]
    pub measured: bool,
}
