//! フォントと色の値。ゲストのオブジェクトは持たない。
//!
//! 名前・家族・特徴は macOS 26 の記録 (`guest/mac/golden/fonts.stdout`)。測った家族の他は持たない。

/// 測った家族。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    /// システムのフォント。
    System,
    /// Helvetica
    Helvetica,
    /// Times New Roman
    Times,
    /// Menlo
    Menlo,
    /// Courier
    Courier,
    /// Arial
    Arial,
    /// Helvetica の細い書体 (家族の名前は Helvetica)。
    HelveticaLight,
}

/// `NSFontTraitMask` のうち、変換を測ったもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trait {
    /// `NSItalicFontMask`
    Italic,
    /// `NSBoldFontMask`
    Bold,
}

impl Trait {
    /// `convertFont:toHaveTrait:` の値の特徴。
    #[must_use]
    pub const fn of(mask: u64) -> Option<Self> {
        match mask {
            1 => Some(Self::Italic),
            2 => Some(Self::Bold),
            _ => None,
        }
    }
}

/// 家族の中の一つの書体。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Face {
    /// 家族。
    pub family: Family,
    /// 太字。
    pub bold: bool,
    /// 斜体。
    pub italic: bool,
}

impl Face {
    /// 部品の初めのフォントの書体。
    pub const SYSTEM: Self = Self::regular(Family::System);

    /// 家族 `family` の、太くも斜めでもない書体。
    pub(crate) const fn regular(family: Family) -> Self {
        Self { family, bold: false, italic: false }
    }

    /// 太くした書体。
    pub(crate) const fn bolder(self) -> Self {
        Self { bold: true, ..self }
    }

    /// 斜めにした書体。
    pub(crate) const fn slanted(self) -> Self {
        Self { italic: true, ..self }
    }

    /// 測った全ての書体。
    pub const ALL: [Self; 26] = [
        Self { family: Family::System, bold: false, italic: false },
        Self { family: Family::System, bold: true, italic: false },
        Self { family: Family::System, bold: false, italic: true },
        Self { family: Family::System, bold: true, italic: true },
        Self { family: Family::Helvetica, bold: false, italic: false },
        Self { family: Family::Helvetica, bold: true, italic: false },
        Self { family: Family::Helvetica, bold: false, italic: true },
        Self { family: Family::Helvetica, bold: true, italic: true },
        Self { family: Family::Times, bold: false, italic: false },
        Self { family: Family::Times, bold: true, italic: false },
        Self { family: Family::Times, bold: false, italic: true },
        Self { family: Family::Times, bold: true, italic: true },
        Self { family: Family::Menlo, bold: false, italic: false },
        Self { family: Family::Menlo, bold: true, italic: false },
        Self { family: Family::Menlo, bold: false, italic: true },
        Self { family: Family::Menlo, bold: true, italic: true },
        Self { family: Family::Courier, bold: false, italic: false },
        Self { family: Family::Courier, bold: true, italic: false },
        Self { family: Family::Courier, bold: false, italic: true },
        Self { family: Family::Courier, bold: true, italic: true },
        Self { family: Family::Arial, bold: false, italic: false },
        Self { family: Family::Arial, bold: true, italic: false },
        Self { family: Family::Arial, bold: false, italic: true },
        Self { family: Family::Arial, bold: true, italic: true },
        Self { family: Family::HelveticaLight, bold: false, italic: false },
        Self { family: Family::HelveticaLight, bold: false, italic: true },
    ];

    /// `+fontWithName:size:` の名前の書体。名前は書体の `fontName` で、システムのフォントは細字だけ。家族の名前は、
    /// 測った Times New Roman と Arial が細字になる。
    ///
    /// # 契約
    /// - 後: 返す書体の名前か家族の名前は `name` @test(sake-mac-core appkit::fonts::tests::a_name_and_its_face_agree)
    #[must_use]
    pub fn named(name: &[u16]) -> Option<Self> {
        // (システムの太字と斜体の名前から作る形は測っていない)
        let is = |known: &str| known.encode_utf16().eq(name.iter().copied());
        for family in [Family::Times, Family::Arial] {
            let face = Self::regular(family);
            if is(face.family_name()) {
                return Some(face);
            }
        }
        for face in Self::ALL {
            if is(face.name()) && (!matches!(face.family, Family::System) || (!face.bold && !face.italic)) {
                return Some(face);
            }
        }
        None
    }

    /// `fontName`。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match (self.family, self.bold, self.italic) {
            (Family::System, false, false) => ".AppleSystemUIFont",
            (Family::System, true, false) => ".SFNS-Bold",
            (Family::System, false, true) => ".SFNS-RegularItalic",
            (Family::System, true, true) => ".SFNS-BoldItalic",
            (Family::Helvetica, false, false) => "Helvetica",
            (Family::Helvetica, true, false) => "Helvetica-Bold",
            (Family::Helvetica, false, true) => "Helvetica-Oblique",
            (Family::Helvetica, true, true) => "Helvetica-BoldOblique",
            (Family::Times, false, false) => "TimesNewRomanPSMT",
            (Family::Times, true, false) => "TimesNewRomanPS-BoldMT",
            (Family::Times, false, true) => "TimesNewRomanPS-ItalicMT",
            (Family::Times, true, true) => "TimesNewRomanPS-BoldItalicMT",
            (Family::Menlo, false, false) => "Menlo-Regular",
            (Family::Menlo, true, false) => "Menlo-Bold",
            (Family::Menlo, false, true) => "Menlo-Italic",
            (Family::Menlo, true, true) => "Menlo-BoldItalic",
            (Family::Courier, false, false) => "Courier",
            (Family::Courier, true, false) => "Courier-Bold",
            (Family::Courier, false, true) => "Courier-Oblique",
            (Family::Courier, true, true) => "Courier-BoldOblique",
            (Family::Arial, false, false) => "ArialMT",
            (Family::Arial, true, false) => "Arial-BoldMT",
            (Family::Arial, false, true) => "Arial-ItalicMT",
            (Family::Arial, true, true) => "Arial-BoldItalicMT",
            // (細い書体に太字は無い: 作る所 (`convert`) が拒む)
            (Family::HelveticaLight, _, false) => "Helvetica-Light",
            (Family::HelveticaLight, _, true) => "Helvetica-LightOblique",
        }
    }

    /// `familyName`。
    #[must_use]
    pub const fn family_name(self) -> &'static str {
        match self.family {
            Family::System => ".AppleSystemUIFont",
            Family::Helvetica | Family::HelveticaLight => "Helvetica",
            Family::Times => "Times New Roman",
            Family::Menlo => "Menlo",
            Family::Courier => "Courier",
            Family::Arial => "Arial",
        }
    }

    /// `traitsOfFont:`。等幅の家族は `NSFixedPitchFontMask` (0x400) を持つ。
    ///
    /// # 契約
    /// - 後: 下の二ビットは斜体と太字 @test(sake-mac-core appkit::fonts::tests::a_trait_is_added_once)
    #[must_use]
    pub const fn traits(self) -> u64 {
        let fixed = match self.family {
            Family::Menlo | Family::Courier => 0x400,
            Family::System | Family::Helvetica | Family::HelveticaLight | Family::Times | Family::Arial => 0,
        };
        let italic = if self.italic { 1 } else { 0 };
        let bold = if self.bold { 2 } else { 0 };
        fixed | italic | bold
    }

    /// `convertFont:toHaveTrait:` の書体。細い書体の変換は測っていないので `None`。
    ///
    /// # 契約
    /// - 後: その特徴を持ち、家族ともう一方は変わらない @test(sake-mac-core appkit::fonts::tests::a_trait_is_added_once)
    #[must_use]
    pub const fn with(self, added: Trait) -> Option<Self> {
        if matches!(self.family, Family::HelveticaLight) {
            return None;
        }
        Some(match added {
            Trait::Italic => Self { italic: true, ..self },
            Trait::Bold => Self { bold: true, ..self },
        })
    }
}

/// 正の有限の大きさ (ポイント)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Points(u64);

impl Points {
    /// 部品の初めの大きさ 13。
    pub const CONTROL: Self = Self(0x402A_0000_0000_0000);

    /// 大きさ。0 以下 (既定の大きさになる) と有限でない値は測っていない。
    ///
    /// # 契約
    /// - 後: 正の有限の値は変えずに持つ @test(sake-mac-core appkit::fonts::tests::sizes_and_channels_are_kept)
    #[must_use]
    pub fn new(size: f64) -> Option<Self> {
        (size.is_finite() && size > 0.0).then(|| Self(size.to_bits()))
    }

    /// 倍精度のビット。
    #[must_use]
    pub const fn bits(self) -> u64 {
        self.0
    }
}

/// フォント。同じ名前と大きさは同じオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Font {
    /// 書体。
    pub face: Face,
    /// 大きさ。
    pub size: Points,
}

impl Font {
    /// 部品の初めのフォント。
    pub const CONTROL: Self = Self { face: Face::SYSTEM, size: Points::CONTROL };
}

/// 色の成分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// 赤。
    Red,
    /// 緑。
    Green,
    /// 青。
    Blue,
    /// 不透明さ。
    Alpha,
}

/// sRGB の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Srgb {
    red: u64,
    green: u64,
    blue: u64,
    alpha: u64,
}

impl Srgb {
    /// 有限の成分の色。0 から 1 の外の値も拡張 sRGB としてそのまま持つ (測った形)。無限大と非数は測っていない。
    ///
    /// # 契約
    /// - 後: 成分は変えずに持つ @test(sake-mac-core appkit::fonts::tests::sizes_and_channels_are_kept)
    #[must_use]
    pub fn new(channels: [f64; 4]) -> Option<Self> {
        let [red, green, blue, alpha] = channels;
        channels.iter().all(|channel| channel.is_finite()).then(|| Self { red: red.to_bits(), green: green.to_bits(), blue: blue.to_bits(), alpha: alpha.to_bits() })
    }

    /// 0 から 1 の成分の、0 から 255 の値 (四捨五入。測った 0.25・0.5・0.75 は 64・128・191)。範囲の外は `None`。
    ///
    /// # 契約
    /// - 後: 255 分の n の成分は n @test(sake-mac-core appkit::fonts::tests::a_byte_channel_reads_back)
    #[must_use]
    pub fn byte(self, channel: Channel) -> Option<u8> {
        let value = f64::from_bits(self.bits(channel));
        if !(0.0..=1.0).contains(&value) {
            return None;
        }
        (0..=u8::MAX).find(|&byte| f64::from(byte) + 0.5 > value * 255.0)
    }

    /// 成分の倍精度のビット。
    #[must_use]
    pub const fn bits(self, channel: Channel) -> u64 {
        match channel {
            Channel::Red => self.red,
            Channel::Green => self.green,
            Channel::Blue => self.blue,
            Channel::Alpha => self.alpha,
        }
    }
}

#[cfg(test)]
mod tests;
