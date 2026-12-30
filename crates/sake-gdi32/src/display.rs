//! 表示の装置の DC の表の行と、Gdi の表の結び付け。規則と処理は [`sake_gdi32_core::display`]。

pub use sake_gdi32_core::display::{Delete, Display, Release, delete_answer, release_answer};
use sake_gdi32_core::display::{self as core, Devices, Opening};
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use crate::{Gdi, Hgdi};

/// 表示の装置の DC の関数。
pub static APIS: [Api; 4] = [
    api!(Gdi32, "CreateDCA", narrow pure(opening) core::create_dc_a),
    api!(Gdi32, "CreateDCW", narrow pure(opening) core::create_dc_w),
    api!(Gdi32, "CreateICA", narrow pure(opening) core::create_ic_a),
    api!(Gdi32, "CreateICW", narrow pure(opening) core::create_ic_w),
];

/// DC を作る関数の借りる状態。
fn opening<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Opening<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Opening { devices: gdi, guest: Guest::new(env, process) }
}

impl Devices for Gdi {
    fn create_display_dc(&mut self, made: Display) -> Option<Hgdi> {
        Gdi::create_display_dc(self, made)
    }
}

impl Gdi {
    /// 表示の装置の DC を、作ったままの段階 `display` で作る。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが尽きれば `None`
    /// - 後: 画面へ描く新しい DC を作り、段階 `display` で覚えてハンドルを返す @test(sake::guests createdc::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(sake::guests createdc::the_default_host_matches_windows)
    pub fn create_display_dc(&mut self, display: Display) -> Option<Hgdi> {
        let handle = self.screen_dc()?;
        self.displays.insert(handle, display);
        Some(handle)
    }

    /// CreateDCA で作った表示の装置の DC の段階。
    ///
    /// # 契約
    /// - 拒む: CreateDCA で作った DC でなければ `None`
    /// - 後: その DC の今の段階 @test(sake::guests createdc::the_default_host_matches_windows)
    #[must_use]
    pub fn display(&self, handle: Hgdi) -> Option<Display> {
        self.displays.get(&handle).copied()
    }

    /// 表示の装置の DC を ReleaseDC の後の段階にする (DC は残す)。
    ///
    /// # 契約
    /// - 後: CreateDCA で作った DC なら段階が `Released` @test(sake::guests createdc::the_default_host_matches_windows)
    pub fn release_display(&mut self, handle: Hgdi) {
        if let Some(display) = self.displays.get_mut(&handle) {
            *display = Display::Released;
        }
    }

    /// 表示の装置の DC を消す。ハンドルと段階 `Deleted` は覚えておく。
    ///
    /// # 契約
    /// - 後: DC が無く、CreateDCA で作った DC なら段階が `Deleted` @test(sake::guests createdc::the_default_host_matches_windows)
    pub fn delete_display(&mut self, handle: Hgdi) {
        self.remove(handle);
        if let Some(display) = self.displays.get_mut(&handle) {
            *display = Display::Deleted;
        }
    }
}
