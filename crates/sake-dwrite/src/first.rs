//! プロセスで初めての呼び出しに限って、最後のエラーが 0 になる規則。
//!
//! Windows の dwrite.dll は要る部品を初めて使うときに読み込み、その跡で最後のエラーを 0 にする。部品は次のように分かれる (Windows 実機
//! guest/dwfirst.golden・dwfirstmon.golden・dwfirstloc.golden・dwfactory.golden): 失敗を投げる仕組み、形式と書体の集まり、描画の設定、
//! モニターの設定、字の設計の寸法、書体の表 (guest/dwfirstface.golden・dwfirsttable.golden)、
//! 字を一対一に置けない文章の解析 (guest/dwfirstdraw.golden)。
//! 形式の準備は投げる仕組みを、モニターの準備は描画の設定を、書体の表の準備は設計の寸法の準備を済ませる。

use sake_save::Save;

/// 準備の要る仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Work {
    /// 投げて失敗する: 知らない種類の工場、知らない方法か知らない地域の数字の置き換え。
    Throw,
    /// 値の範囲を確かめた後の CreateTextFormat (地域の誤りも含む) と、システムの書体の集まりを作る。
    Format,
    /// 描画の設定を作る。
    Params,
    /// モニターの描画の設定を作る。
    Monitor,
    /// 書体の実体の、字の設計の寸法を読む。
    Design,
    /// 書体の実体の表か輪郭を読むか、ファイルを調べる。
    Table,
    /// システムの代わりの書体を渡す。
    Fallback,
    /// 文字と字を一対一に置けないレイアウトを置く (guest/dwfirstdraw.golden)。
    Shaping,
    /// 私用の文字に代わりの書体が無かった (外字の書体のファイルを探して、最後のエラーが ERROR_FILE_NOT_FOUND になる)。
    Private,
}

/// 済ませた準備。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct First {
    /// 投げる仕組み。
    #[save(1)]
    throw: bool,
    /// 形式。
    #[save(2)]
    format: bool,
    /// 描画の設定。
    #[save(3)]
    params: bool,
    /// モニターの設定。
    #[save(4)]
    monitor: bool,
    /// 字の設計の寸法。
    #[save(5)]
    design: bool,
    /// 書体の表。
    #[save(6)]
    table: bool,
    /// 代わりの書体。
    #[save(7)]
    fallback: bool,
    /// 外字の書体。
    #[save(8)]
    private: bool,
    /// 字を一対一に置けない文章の準備。
    #[save(9, absent = false)]
    shaping: bool,
}

impl First {
    /// `work` をする。初めてなら真 (最後のエラーが 0 になる)。
    ///
    /// # 契約
    /// - 後: その仕事の準備が済んでいなければ真。`work` の準備と、形式なら投げる仕組み、モニターなら描画の設定、書体の表なら設計の寸法の準備も済む @kani(dwrite_first_works) @test(sake::guests dwfirst::the_default_host_matches_windows) @test(sake::guests dwfirstmon::the_default_host_matches_windows) @test(sake::guests dwfirstloc::the_default_host_matches_windows) @test(sake::guests dwfirstface::the_default_host_matches_windows) @test(sake::guests dwfirsttable::the_default_host_matches_windows) @test(sake::guests dwfirstdraw::the_default_host_matches_windows)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, Work) -> bool)]
    pub(super) const fn does(&mut self, work: Work) -> bool {
        match work {
            Work::Throw => !core::mem::replace(&mut self.throw, true),
            Work::Format => {
                self.throw = true;
                !core::mem::replace(&mut self.format, true)
            }
            Work::Params => !core::mem::replace(&mut self.params, true),
            Work::Monitor => {
                self.params = true;
                !core::mem::replace(&mut self.monitor, true)
            }
            Work::Design => !core::mem::replace(&mut self.design, true),
            Work::Table => {
                self.design = true;
                !core::mem::replace(&mut self.table, true)
            }
            Work::Fallback => !core::mem::replace(&mut self.fallback, true),
            Work::Private => !core::mem::replace(&mut self.private, true),
            Work::Shaping => !core::mem::replace(&mut self.shaping, true),
        }
    }
}
