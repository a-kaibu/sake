//! 他の DLL (d3dx9 の ID3DXFont) が持つ、フォントを選んだメモリ DC。

use sake::run::CodePage;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::{FACE_LEN, Font, Glyphs, HEADER_LEN, LOGFONTW_LEN, NAME_UNITS, header_words, wide_face};
use crate::text::logfont::{DESIGN_STAMP, Written};
use crate::text::{TextDc, system, sysfont_of, system_longs, wire};
use crate::{Gdi, Hgdi, Life, Object, Surface};

/// フォントを選んだ DC。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct HeldFont {
    /// メモリ DC。
    #[save(1)]
    pub dc: u32,
    /// 選んだ論理フォント。
    #[save(2)]
    pub font: u32,
}

impl Gdi {
    /// CreateCompatibleDC(NULL)、CreateFontIndirectW(`logfont`)、SelectObject をまとめたもの。
    ///
    /// # 契約
    /// - 拒む: CreateFontIndirectW の拒む名前、オブジェクトが尽きれば `None`
    /// - 後: `logfont` のフォントを選んだ新しいメモリ DC @test(sake::guests d3dxfont::the_default_host_matches_windows)
    #[must_use]
    pub fn hold_font(&mut self, logfont: &[u8; LOGFONTW_LEN], page: CodePage) -> Option<HeldFont> {
        let (head, names) = logfont.split_at_checked(HEADER_LEN)?;
        let units: Vec<u16> = names.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).take(NAME_UNITS).collect();
        let face = wide_face(units.get(..FACE_LEN).absent(Absent::PastEnd, &units), page).ok()?;
        let mut made = Font { header: header_words(head), face, bound: super::Bound::Nothing, written: Some(Written::new(units, DESIGN_STAMP)), glyphs: Glyphs::Measured };
        made.bound = super::bind(self, &made, page);
        let font = self.insert(Object::Font(Box::new(made), Life::Live))?;
        let surface = Surface::Bitmap(self.default_bitmap());
        let mut state = self.new_dc(surface, None);
        state.state.font = state.state.font.chosen(font);
        let Some(dc) = self.insert(Object::Dc(state)) else {
            self.remove(font);
            return None;
        };
        Some(HeldFont { dc: dc.0, font: font.0 })
    }

    /// [`Gdi::hold_font`] の DC とフォントを消す。
    ///
    /// # 契約
    /// - 後: DC とフォントが無い @test(sake::guests d3dxfont::the_default_host_matches_windows)
    pub fn drop_held(&mut self, held: HeldFont) {
        self.remove(Hgdi(held.dc));
        self.remove(Hgdi(held.font));
    }

    /// `held` の DC の GetTextMetricsW の 60 バイト。
    ///
    /// # 契約
    /// - 拒む: 測ったフォントでも機械のフォントでもなければ `None`
    /// - 後: [`get_text_metrics_w`] の書く 60 バイト @test(sake::guests d3dxfont::the_default_host_matches_windows)
    #[must_use]
    pub fn held_metrics(&self, held: HeldFont, page: CodePage) -> Option<[u8; 60]> {
        if let Some(font) = self.measured_font(held.dc, page) {
            return sake::guest::le_bytes(&font.wide).try_into().ok();
        }
        let (face, logical) = sysfont_of(self, TextDc::new(self, "ID3DXFont::GetTextMetricsW", held.dc).ok()?)?;
        let metrics = system::metrics(&self.system, face, logical).ok()?;
        let chars = metrics.chars.wide(metrics.charset, page)?;
        let longs = wire::longs(system_longs(&metrics))?;
        wire::textmetricw_bytes(longs, chars, [0, 0, 0, metrics.pitch_and_family, metrics.charset]).try_into().ok()
    }

    /// `held` の DC の GetTextMetricsA の 53 バイト。
    ///
    /// # 契約
    /// - 拒む: 測ったフォントでも機械のフォントでもなければ `None`
    /// - 後: GetTextMetricsA の書く 53 バイト @test(sake::guests d3dxfont::the_default_host_matches_windows)
    #[must_use]
    pub fn held_metrics_ansi(&self, held: HeldFont, page: CodePage) -> Option<Vec<u8>> {
        if let Some(font) = self.measured_font(held.dc, page) {
            let mut bytes: Vec<u8> = font.wide.iter().take(11).flat_map(|word| word.to_le_bytes()).collect();
            bytes.extend_from_slice(&font.tail);
            return Some(bytes);
        }
        let (face, logical) = sysfont_of(self, TextDc::new(self, "ID3DXFont::GetTextMetricsA", held.dc).ok()?)?;
        let metrics = system::metrics(&self.system, face, logical).ok()?;
        let [first, last, default, brk] = metrics.chars.ansi(face.code_page)?;
        let longs = wire::longs(system_longs(&metrics))?;
        Some(wire::textmetrica_bytes(longs, [first, last, default, brk, 0, 0, 0, metrics.pitch_and_family, metrics.charset]))
    }
}
