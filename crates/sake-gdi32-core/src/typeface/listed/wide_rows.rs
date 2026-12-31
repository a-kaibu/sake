//! W の列挙の書体と、呼び戻しへ渡すバイト。

use sake_kernel32_core::codepage::CodePage;

use super::WIDE_LISTS;

/// 測った W の列挙の一つの書体 (guest/widefont.ja-golden の一行)。
#[derive(Debug)]
pub struct WideListed {
    /// FontType。
    pub kind: u32,
    /// LOGFONTW の名前。
    pub face: &'static [u16],
    /// 全体の名前 (elfFullName)。
    pub full: &'static [u16],
    /// 形の名前 (elfStyle)。
    pub style: &'static [u16],
    /// 文字集合の名前 (elfScript)。
    pub script: &'static [u16],
    /// LOGFONTW の名前の前の 7 語。
    pub font: &'static [u32; 7],
    /// NEWTEXTMETRICEXW の 25 語。
    pub metric: &'static [u32; 25],
}

/// 測った W の家族の列挙の一つの書体 (guest/fontfamw.golden の一行)。
#[derive(Debug)]
pub struct WideFamily {
    /// FontType。
    pub kind: u32,
    /// 名前、全体の名前 (elfFullName)、形の名前 (elfStyle)。
    pub names: [&'static str; 3],
    /// LOGFONTW の名前の前の 7 語。
    pub font: [u32; 7],
    /// TrueType なら NEWTEXTMETRICW の 19 語、他は TEXTMETRICW の 15 語。
    pub metric: &'static [u32],
}

/// `ROOM` 単位の名前の欄。
///
/// # 契約
/// - 後: 名前の単位を前から置き、残りは 0。収まらない単位は落とす @kani(gdi_wide_name_field) @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
fn field<const ROOM: usize>(name: &[u16]) -> [u16; ROOM] {
    let mut units = [0; ROOM];
    for (slot, unit) in units.iter_mut().zip(name) {
        *slot = *unit;
    }
    units
}

/// ENUMLOGFONTW の 284 バイト: LOGFONTW の名前の前の 7 語と、名前・全体の名前・形の名前。
///
/// # 契約
/// - 後: 名前は各々の欄の NUL の後ろが 0 @test(sake::guests japan::widefont::the_japanese_host_matches_windows) @test(sake::guests fontfamw::the_default_host_matches_windows)
fn log_font_bytes(font: &[u32; 7], (face, full, style): (&[u16], &[u16], &[u16])) -> Vec<u8> {
    let mut bytes: Vec<u8> = font.iter().flat_map(|word| word.to_le_bytes()).collect();
    let mut put = |units: &[u16]| bytes.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    put(&field::<32>(face));
    put(&field::<64>(full));
    put(&field::<32>(style));
    bytes
}

impl WideListed {
    /// 呼び戻しの 1 つ目の引数 (ENUMLOGFONTEXW の 348 バイト)。
    ///
    /// # 契約
    /// - 後: LOGFONTW の名前の前の 7 語、名前、全体の名前、形の名前、文字集合の名前 (各々 NUL の後ろは 0) @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
    #[must_use]
    pub fn enum_log_font(&self) -> Vec<u8> {
        let mut bytes = log_font_bytes(self.font, (self.face, self.full, self.style));
        bytes.extend(field::<32>(self.script).iter().flat_map(|unit| unit.to_le_bytes()));
        bytes
    }

    /// 呼び戻しの 2 つ目の引数 (NEWTEXTMETRICEXW の 100 バイト)。
    ///
    /// # 契約
    /// - 後: 25 語 @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
    #[must_use]
    pub fn metrics(&self) -> Vec<u8> {
        self.metric.iter().flat_map(|word| word.to_le_bytes()).collect()
    }
}

impl WideFamily {
    /// 呼び戻しの 1 つ目の引数 (ENUMLOGFONTW の 284 バイト)。
    ///
    /// # 契約
    /// - 後: LOGFONTW の名前の前の 7 語、名前、全体の名前、形の名前 (各々 NUL の後ろは 0) @test(sake::guests fontfamw::the_default_host_matches_windows)
    #[must_use]
    pub fn enum_log_font(&self) -> Vec<u8> {
        let [face, full, style] = self.names.map(|name| name.encode_utf16().collect::<Vec<u16>>());
        log_font_bytes(&self.font, (&face, &full, &style))
    }

    /// 呼び戻しの 2 つ目の引数 (NEWTEXTMETRICW の 76 バイトか TEXTMETRICW の 60 バイト)。
    ///
    /// # 契約
    /// - 後: 測った語 @test(sake::guests fontfamw::the_default_host_matches_windows)
    #[must_use]
    pub fn metrics(&self) -> Vec<u8> {
        self.metric.iter().flat_map(|word| word.to_le_bytes()).collect()
    }
}

/// 番号 `list` の列挙の `index` 番目の書体。
///
/// # 契約
/// - 拒む: 表に無い番号なら `None`
/// - 後: 表の書体 @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
#[must_use]
pub fn listed_wide(list: usize, index: u16) -> Option<&'static WideListed> {
    WIDE_LISTS.get(list).and_then(|(_, _, _, rows)| rows.get(usize::from(index)))
}

/// 測った W の列挙の番号と書体の数。
///
/// # 契約
/// - 拒む: 測っていないコードページ、文字集合と名前の組なら `None`
/// - 後: コードページと文字集合と名前の同じ列挙の番号と、その書体の数 @test(sake::guests japan::widefont::the_japanese_host_matches_windows) @test(sake::guests fontenumw::the_default_host_matches_windows)
#[must_use]
pub fn measured_wide(page: CodePage, charset: u8, face: &[u16]) -> Option<(usize, u16)> {
    let page = match page {
        CodePage::Japanese => 932,
        CodePage::Western => 1252,
    };
    let same = |(known_page, known_charset, known_face, _): &(u16, u8, &str, &[WideListed])| *known_page == page && *known_charset == charset && known_face.encode_utf16().eq(face.iter().copied());
    let list = WIDE_LISTS.iter().position(same)?;
    let (_, _, _, rows) = WIDE_LISTS.get(list)?;
    Some((list, u16::try_from(rows.len()).ok()?))
}

#[cfg(kani)]
mod proofs;
