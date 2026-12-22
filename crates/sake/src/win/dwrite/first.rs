//! プロセスで初めての呼び出しに限って、最後のエラーが 0 になる規則。
//!
//! Windows の dwrite.dll は要る部品を初めて使うときに読み込み、その跡で最後のエラーを 0 にする。部品は四つに分かれる (Windows 実機
//! guest/dwfirst.golden・dwfirstmon.golden・dwfirstloc.golden・dwfactory.golden): 失敗を投げる仕組み、形式、描画の設定、モニターの設定。
//! 形式の準備は投げる仕組みを、モニターの準備は描画の設定の準備を済ませる。

/// 準備の要る仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Work {
    /// 投げて失敗する: 知らない種類の工場、知らない方法か知らない地域の数字の置き換え。
    Throw,
    /// 値の範囲を確かめた後の CreateTextFormat (地域の誤りも含む)。
    Format,
    /// 描画の設定を作る。
    Params,
    /// モニターの描画の設定を作る。
    Monitor,
}

/// 済ませた準備。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct First {
    /// 投げる仕組み。
    throw: bool,
    /// 形式。
    format: bool,
    /// 描画の設定。
    params: bool,
    /// モニターの設定。
    monitor: bool,
}

impl First {
    /// `work` をする。初めてなら真 (最後のエラーが 0 になる)。
    ///
    /// # 契約
    /// - 後: その仕事の準備が済んでいなければ真。`work` の準備と、形式なら投げる仕組み、モニターなら描画の設定の準備も済む @kani(dwrite_first_works) @test(sake::guests dwfirst::the_default_host_matches_windows) @test(sake::guests dwfirstmon::the_default_host_matches_windows) @test(sake::guests dwfirstloc::the_default_host_matches_windows)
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
        }
    }
}
