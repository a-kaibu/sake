//! 標準のフォントを、既定のコードページの Windows のものにする。

use sake::run::CodePage;

use crate::{Gdi, Object, japanese_stock_fonts, stock};

const DEFAULT_GUI_FONT: u32 = 17;

impl Gdi {
    /// 標準のフォントを、コードページ `page` の Windows のものにし、DEFAULT_GUI_FONT は同じ LOGFONT で作ったフォントと同じ実体に対応づける。
    ///
    /// # 契約
    /// - 後: 932 なら日本語版、1252 なら英語版の Windows の論理フォント。他の標準のオブジェクトは同じ @test(sake::guests stock::the_default_host_matches_windows) @test(sake::guests japan::stock::the_japanese_host_matches_windows)
    /// - 後: DEFAULT_GUI_FONT の測り方は CreateFontIndirect の同じ論理フォントと同じ @test(sake::guests listfont::the_default_host_matches_windows)
    pub(crate) fn use_stock_fonts(&mut self, page: CodePage) {
        match page {
            CodePage::Western => {}
            CodePage::Japanese => {
                for (index, object) in japanese_stock_fonts() {
                    self.objects.insert(stock(index), object);
                }
            }
        }
        let handle = stock(DEFAULT_GUI_FONT);
        let Some(Object::Font(font, _)) = self.objects.get(&handle) else { return };
        let bound = crate::text::font::bind(self, font, page);
        if let Some(Object::Font(font, _)) = self.objects.get_mut(&handle) {
            font.bound = bound;
        }
    }
}
