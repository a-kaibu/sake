//! ウィンドウの枠の用意の段階。

use sake_save::Save;

#[cfg(kani)]
mod proofs;

/// ウィンドウの枠の用意の段階。枠を用意していない子を見せることはないので、三つのどれか一つになる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Border {
    /// まだ用意していない: 初めての WM_NCCALCSIZE の既定の処理か、その前 (WM_NCCREATE の中) の枠の変化 (SetMenu) が、題名の欄の
    /// あるウィンドウで初めに最後のエラーを 0 にする (Windows 実機 guest/createerr.golden・vclform.golden)。
    #[save(1)]
    Raw,
    /// 用意した。
    #[save(2)]
    Ready,
    /// 見せてから WM_NCPAINT をまだ送っていない (最初の WM_PAINT の処理が WM_ERASEBKGND の前に送る。見せたダイアログや見える親の中で見せたゲストの子。guest/dlgstart.golden・
    /// childseen.golden)。
    #[save(3)]
    Unpainted,
}

impl Border {
    /// 枠を用意する。
    ///
    /// # 契約
    /// - 後: まだ用意していなかったら真で [`Border::Ready`] になる。他は偽で変わらない @kani(user_border_stages) @test(sake::guests vclform::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの段階でも (場合を分けるだけ)
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    pub const fn prepare(&mut self) -> bool {
        let raw = matches!(self, Border::Raw);
        if raw {
            *self = Border::Ready;
        }
        raw
    }

    /// 見せたので、WM_NCPAINT を送るか (`unpainted`) を決める。
    ///
    /// # 契約
    /// - 後: `unpainted` なら [`Border::Unpainted`]。他は送る印だけを消す ([`Border::painted`]) @kani(user_border_stages) @test(sake::guests childseen::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの段階でも (場合を分けるだけ)
    #[flux_rs::spec(fn(&mut Self, bool))]
    pub const fn shown(&mut self, unpainted: bool) {
        if unpainted {
            *self = Border::Unpainted;
        } else {
            self.painted();
        }
    }

    /// 見せてからの WM_NCPAINT を送ったか、要らなくなった。
    ///
    /// # 契約
    /// - 後: WM_NCPAINT をまだ送っていなかったら真で [`Border::Ready`] になる。他は偽で変わらない @kani(user_border_stages) @test(sake::guests vclform::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの段階でも (場合を分けるだけ)
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    pub const fn painted(&mut self) -> bool {
        let unpainted = matches!(self, Border::Unpainted);
        if unpainted {
            *self = Border::Ready;
        }
        unpainted
    }
}
