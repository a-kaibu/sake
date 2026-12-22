//! 登録と書き込みの印と、シェーダーの語への符号化 (D3DSHADER_PARAM の形)。

use crate::win::cases::D3dx9Case;

/// 登録の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bank {
    /// 一時登録 r。
    Temporary,
    /// 補間した色 v。
    Color,
    /// 定数 c。
    Constant,
    /// テクスチャ t。
    Texture,
}

impl Bank {
    /// ピクセルシェーダー 1.1 の登録の数。
    ///
    /// # 契約
    /// - 後: r と v は 2、c は 8、t は 4 (guest/asmps10.golden の write.temp2・read.color2・read.constant7・read.constant8・tex.texture4) @kani(d3dx_register_words)
    #[flux_rs::spec(fn(Self) -> u8{n: 2 <= n && n <= 8})]
    pub(super) const fn count(self) -> u8 {
        match self {
            Bank::Temporary | Bank::Color => 2,
            Bank::Constant => 8,
            Bank::Texture => 4,
        }
    }

    /// 名前の英字。
    ///
    /// # 契約
    /// - 後: r・v・c・t @test(registers_split_into_bank_number_and_suffix)
    pub(super) const fn letter(self) -> char {
        match self {
            Bank::Temporary => 'r',
            Bank::Color => 'v',
            Bank::Constant => 'c',
            Bank::Texture => 't',
        }
    }

    /// 語の種類のビットと最上位のビット。
    ///
    /// # 契約
    /// - 後: D3DSPR_TEMP・INPUT・CONST・TEXTURE を 28 ビット目から置き、最上位を立てた語 @kani(d3dx_register_words)
    #[flux_rs::spec(fn(Self) -> u32{n: n >= 0x80000000})]
    const fn word(self) -> u32 {
        match self {
            Bank::Temporary => 0x8000_0000,
            Bank::Color => 0x9000_0000,
            Bank::Constant => 0xA000_0000,
            Bank::Texture => 0xB000_0000,
        }
    }
}

/// 数の範囲に収まる登録。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Register {
    /// 種類。
    pub(super) bank: Bank,
    /// 番号。
    pub(super) number: u8,
}

impl core::fmt::Display for Register {
    /// `r0` のような名前。
    ///
    /// # 契約
    /// - 後: 種類の英字と番号 @test(registers_split_into_bank_number_and_suffix)
    /// - 変える: out
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(out, "{}{}", self.bank.letter(), self.number)
    }
}

/// 登録の語の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reading<'a> {
    /// 登録と、`.` の後ろの文字 (無ければ空)。
    Register(Register, &'a str),
    /// 番号が範囲の外の登録 (X2005)。
    OutOfRange,
}

/// 語 `word` (`r0.rgb` など) を登録として読む。
///
/// # 契約
/// - 拒む: 英字一つと一桁の番号でない名前、範囲の外の番号に印の付いた語なら `UnmeasuredSource`
/// - 後: 登録と `.` の後ろの文字。番号が種類の数以上なら `OutOfRange` @test(registers_split_into_bank_number_and_suffix)
pub(super) fn register(word: &str) -> Result<Reading<'_>, D3dx9Case> {
    let (name, suffix) = word.split_once('.').unwrap_or((word, ""));
    if name.len() != word.len() && suffix.is_empty() {
        return Err(D3dx9Case::UnmeasuredSource);
    }
    let &[letter, digit @ b'0'..=b'9'] = name.as_bytes() else { return Err(D3dx9Case::UnmeasuredSource) };
    let bank = match letter {
        b'r' => Bank::Temporary,
        b'v' => Bank::Color,
        b'c' => Bank::Constant,
        b't' => Bank::Texture,
        _ => return Err(D3dx9Case::UnmeasuredSource),
    };
    let number = digit.saturating_sub(b'0');
    if number < bank.count() {
        Ok(Reading::Register(Register { bank, number }, suffix))
    } else if suffix.is_empty() {
        Ok(Reading::OutOfRange)
    } else {
        Err(D3dx9Case::UnmeasuredSource)
    }
}

/// 赤・緑・青・透明度の印 (赤が一番下のビット)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Channels(pub(super) u8);

impl Channels {
    /// 無し。
    pub(super) const NONE: Channels = Channels(0);
    /// 赤・緑・青。
    pub(super) const COLOR: Channels = Channels(0b0111);
    /// 透明度。
    pub(super) const ALPHA: Channels = Channels(0b1000);
    /// 全て。
    pub(super) const ALL: Channels = Channels(0b1111);

    /// `self` にあって `other` に無いもの。
    ///
    /// # 契約
    /// - 後: 差の印 @kani(d3dx_reads_of_a_source)
    #[flux_rs::spec(fn(Self, Self) -> Self)]
    pub(super) const fn without(self, other: Channels) -> Channels {
        Channels(self.0 & !other.0)
    }

    /// どちらかにあるもの。
    ///
    /// # 契約
    /// - 後: 和の印 @kani(d3dx_written_registers)
    #[flux_rs::spec(fn(Self, Self) -> Self)]
    pub(super) const fn with(self, other: Channels) -> Channels {
        Channels(self.0 | other.0)
    }
}

/// 書き先の `.` の後ろの文字の印。
///
/// # 契約
/// - 拒む: `r`・`g`・`b`・`a` か `x`・`y`・`z`・`w` をその順に一度ずつ並べたものでなければ `UnmeasuredSource`
/// - 後: 空なら全て、他は書いた印 @test(masks_and_selectors_follow_the_measured_forms)
pub(super) fn mask(suffix: &str) -> Result<Channels, D3dx9Case> {
    if suffix.is_empty() {
        return Ok(Channels::ALL);
    }
    ["rgba", "xyzw"].into_iter().find_map(|names| ordered(names, suffix)).ok_or(D3dx9Case::UnmeasuredSource)
}

/// `suffix` の文字が `names` の順に一度ずつ並ぶなら、その印。
///
/// # 契約
/// - 拒む: `names` に無い文字か、順に並ばない文字があれば `None`
/// - 後: 並んだ文字の印 @test(masks_and_selectors_follow_the_measured_forms)
fn ordered(names: &str, suffix: &str) -> Option<Channels> {
    let mut left = suffix.bytes().peekable();
    let mut found = Channels::NONE;
    for (name, bit) in names.bytes().zip([1, 2, 4, 8]) {
        if left.next_if_eq(&name).is_some() {
            found = found.with(Channels(bit));
        }
    }
    left.next().is_none().then_some(found)
}

/// 読み元の `.` の後ろの選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Selector {
    /// そのまま。
    Whole,
    /// 透明度を全ての印へ。
    Alpha,
    /// 青を全ての印へ (透明度の計算だけで許される)。
    Blue,
    /// 許されない並び (`.rgb`)。
    Color,
}

/// 読み元の `.` の後ろの文字の選び方。
///
/// # 契約
/// - 拒む: 測っていない並びなら `UnmeasuredSource`
/// - 後: 空と `.rgba`・`.xyzw` は `Whole`、`.a`・`.w` は `Alpha`、`.b`・`.z` は `Blue`、`.rgb`・`.xyz` は `Color` @test(masks_and_selectors_follow_the_measured_forms)
pub(super) fn selector(suffix: &str) -> Result<Selector, D3dx9Case> {
    match suffix {
        "" | "rgba" | "xyzw" => Ok(Selector::Whole),
        "a" | "w" => Ok(Selector::Alpha),
        "b" | "z" => Ok(Selector::Blue),
        "rgb" | "xyz" => Ok(Selector::Color),
        _ => Err(D3dx9Case::UnmeasuredSource),
    }
}

/// 書き先の語。
///
/// # 契約
/// - 後: 種類・番号と、16 ビット目からの書き込みの印 @test(sake::guests asmps10::the_default_host_matches_windows) @kani(d3dx_register_words)
///
/// 篩型で絞らない: 登録と印はどの値でも (並べるだけ)
#[flux_rs::spec(fn(Register, Channels) -> u32)]
pub(super) fn destination(register: Register, mask: Channels) -> u32 {
    register.bank.word() | u32::from(register.number) | u32::from(mask.0) << 16
}

/// 読み元の語。
///
/// # 契約
/// - 後: 種類・番号と、16 ビット目からの選び方 (そのままなら 0xE4、透明度なら 0xFF) @test(sake::guests asmps10::the_default_host_matches_windows) @kani(d3dx_register_words)
///
/// 篩型で絞らない: 登録はどの値でも (並べるだけ)
#[flux_rs::spec(fn(Register, bool) -> u32)]
pub(super) fn source(register: Register, alpha: bool) -> u32 {
    let swizzle = if alpha { 0x00FF_0000 } else { 0x00E4_0000 };
    register.bank.word() | u32::from(register.number) | swizzle
}

/// 印 `target` へ書く命令の、読み元の読む印。`product` は色の内積 (dp3) か。
///
/// # 契約
/// - 後: 透明度を選べば透明度だけ、内積は赤・緑・青、他は書く印と同じ @test(sake::guests asmps10::the_default_host_matches_windows) @kani(d3dx_reads_of_a_source)
#[flux_rs::spec(fn(Channels, bool, bool) -> Channels)]
pub(super) const fn reads(target: Channels, alpha: bool, product: bool) -> Channels {
    if alpha {
        Channels::ALPHA
    } else if product {
        Channels::COLOR
    } else {
        target
    }
}

#[cfg(test)]
mod tests {
    use super::{Bank, Channels, D3dx9Case, Reading, Register, Selector, mask, register, selector};

    /// 登録の名前は、種類・番号・印に分かれ、名前に戻る。
    #[test]
    fn registers_split_into_bank_number_and_suffix() {
        for (word, bank, number, suffix) in [("r0", Bank::Temporary, 0, ""), ("t3.a", Bank::Texture, 3, "a"), ("c7.rgba", Bank::Constant, 7, "rgba"), ("v1", Bank::Color, 1, "")] {
            let expected = Register { bank, number };
            assert_eq!(register(word), Ok(Reading::Register(expected, suffix)));
            assert!(word.starts_with(&expected.to_string()));
        }
        for word in ["r2", "r9", "v2", "c8", "t4"] {
            assert_eq!(register(word), Ok(Reading::OutOfRange));
        }
        for word in ["r", "r10", "r2.a", "b0", "foo", "R0", "r0."] {
            assert_eq!(register(word), Err(D3dx9Case::UnmeasuredSource), "{word}");
        }
    }

    /// 書き込みの印と読み元の選び方。
    #[test]
    fn masks_and_selectors_follow_the_measured_forms() {
        for (suffix, bits) in [("", 15), ("rgba", 15), ("xyzw", 15), ("rgb", 7), ("xyz", 7), ("a", 8), ("w", 8), ("rb", 5), ("yw", 10)] {
            assert_eq!(mask(suffix), Ok(Channels(bits)), "{suffix}");
        }
        for suffix in ["ar", "rr", "ry", "q"] {
            assert_eq!(mask(suffix), Err(D3dx9Case::UnmeasuredSource), "{suffix}");
        }
        for (suffix, expected) in [("", Selector::Whole), ("xyzw", Selector::Whole), ("w", Selector::Alpha), ("z", Selector::Blue), ("rgb", Selector::Color)] {
            assert_eq!(selector(suffix), Ok(expected), "{suffix}");
        }
        assert_eq!(selector("ggg"), Err(D3dx9Case::UnmeasuredSource));
    }
}
