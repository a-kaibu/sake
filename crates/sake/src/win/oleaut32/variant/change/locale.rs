//! 数と日時の文字列のロケールと、文字列の読み進め方。
//!
//! 全て Windows 実機 (guest/vartext.golden・guest/varjapan.golden・guest/varflag.golden) で測った。日本語は、数と日時の文字列を読む前に全角の ASCII を半角にする。
//! 英語はしない。

/// 0 と LOCALE_USER_DEFAULT と LOCALE_SYSTEM_DEFAULT。
const DEFAULTS: [u32; 3] = [0, 0x400, 0x800];
/// 米国の英語。
const ENGLISH: u32 = 0x409;
/// 日本の日本語。
const JAPANESE: u32 = 0x411;

/// 測ったロケール。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Locale {
    /// 米国の英語 (0x409)。
    English,
    /// 日本の日本語 (0x411)。
    Japanese,
}

impl Locale {
    /// 番号 `id` のロケール。既定は `default`。
    ///
    /// # 契約
    /// - 拒む: 測っていないロケールなら `None`
    /// - 後: 0・0x400・0x800 は `default` @test(sake::guests varflag::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32, Locale) -> Option<Locale>)]
    pub(super) fn of(id: u32, default: Locale) -> Option<Locale> {
        match id {
            ENGLISH => Some(Locale::English),
            JAPANESE => Some(Locale::Japanese),
            _ => DEFAULTS.contains(&id).then_some(default),
        }
    }

    /// 読む前に揃えた文字。
    ///
    /// # 契約
    /// - 後: 日本語なら全角の ASCII を半角にする。他は元のまま @test(sake::guests varjapan::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 文字はどの値でも (範囲で比べるだけ)
    #[flux_rs::spec(fn(Self, u16) -> u16)]
    const fn folded(self, unit: u16) -> u16 {
        match (self, unit) {
            (Locale::Japanese, 0xFF01..=0xFF5E) => unit.wrapping_sub(0xFEE0),
            (Locale::Japanese | Locale::English, _) => unit,
        }
    }

    /// 文字 `unit` (揃える前) が通貨の印か。
    ///
    /// # 契約
    /// - 後: 英語は `$` と全角の `$`、日本語は半角の逆斜線と二つの円記号 @test(sake::guests varjapan::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 文字はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, u16) -> bool)]
    const fn currency(self, unit: u16) -> bool {
        match self {
            Locale::English => matches!(unit, 0x24 | 0xFF04),
            Locale::Japanese => matches!(unit, 0x5C | 0xA5 | 0xFFE5),
        }
    }
}

/// 空白の文字か。
///
/// # 契約
/// - 後: 表の文字だけ真。NEL と NBSP と全角の空白も空白で、FEFF と 200B は違う @test(sake::guests vardec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u16) -> bool)]
const fn blank(unit: u16) -> bool {
    matches!(unit, 9..=0xD | 0x20 | 0x85 | 0xA0 | 0x1680 | 0x180E | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000)
}

/// 文字列を前から読む。
#[derive(Debug, Clone)]
pub(super) struct Cursor<'a> {
    /// 残りの文字 (NUL の前まで)。
    left: &'a [u16],
    /// ロケール。
    locale: Locale,
}

impl<'a> Cursor<'a> {
    /// `units` の先頭から、始めの NUL の前まで読む。
    ///
    /// # 契約
    /// - 後: 始めの NUL から後ろは無いものとする @test(sake::guests vartext::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&[u16], Locale) -> Cursor)]
    pub(super) fn new(units: &'a [u16], locale: Locale) -> Cursor<'a> {
        Cursor { left: units.split(|&unit| unit == 0).next().unwrap_or(&[]), locale }
    }

    /// 次の文字 (揃えた後)。
    ///
    /// # 契約
    /// - 拒む: 終わりなら `None`
    /// - 後: 読み進めない
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Option<u16>)]
    pub(super) fn peek(&self) -> Option<u16> {
        self.left.first().map(|&unit| self.locale.folded(unit))
    }

    /// 次の ASCII の文字。他の文字は 0。
    ///
    /// # 契約
    /// - 拒む: 終わりなら `None`
    /// - 後: 読み進めない
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Option<u8>)]
    pub(super) fn ascii(&self) -> Option<u8> {
        self.peek().map(|unit| u8::try_from(unit).ok().filter(u8::is_ascii).unwrap_or(0))
    }

    /// 次の文字へ進む。
    ///
    /// # 契約
    /// - 後: 終わりなら何もしない
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self))]
    pub(super) fn step(&mut self) {
        self.left = self.left.split_first().map_or(&[], |(_, rest)| rest);
    }

    /// 終わりまで読んだか。
    ///
    /// # 契約
    /// - 後: 残りの文字が無ければ真
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn done(&self) -> bool {
        self.left.is_empty()
    }

    /// 空白を読み飛ばす。
    ///
    /// # 契約
    /// - 後: 一つでも在れば真
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    pub(super) fn blanks(&mut self) -> bool {
        let before = self.left.len();
        while self.left.first().is_some_and(|&unit| blank(unit)) {
            self.step();
        }
        self.left.len() != before
    }

    /// 通貨の印を一つ読む。
    ///
    /// # 契約
    /// - 後: 在れば読み進めて真
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    pub(super) fn currency(&mut self) -> bool {
        let found = self.left.first().is_some_and(|&unit| self.locale.currency(unit));
        if found {
            self.step();
        }
        found
    }

    /// 次に続く `radix` 進の数字の列を読む。
    ///
    /// # 契約
    /// - 前: 進法は 2 から 36 @flux
    /// - 後: 数字の値を順に並べたもの。無ければ空
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, u32{v: 2 <= v && v <= 36}) -> Vec<u8>)]
    pub(super) fn digits(&mut self, radix: u32) -> Vec<u8> {
        let mut digits = Vec::new();
        while let Some(digit) = self.ascii().and_then(|unit| char::from(unit).to_digit(radix)).and_then(|digit| u8::try_from(digit).ok()) {
            digits.push(digit);
            self.step();
        }
        digits
    }

    /// 次に続く英字の列を、小文字で読む。
    ///
    /// # 契約
    /// - 後: 小文字にした列。無ければ空
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self) -> String)]
    pub(super) fn letters(&mut self) -> String {
        let mut letters = String::new();
        while let Some(unit) = self.ascii().filter(u8::is_ascii_alphabetic) {
            letters.push(char::from(unit.to_ascii_lowercase()));
            self.step();
        }
        letters
    }

    /// 次が `word` なら読む。
    ///
    /// # 契約
    /// - 後: 揃えた文字が全て同じなら読み進めて真。他は進めない
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self, &str) -> bool)]
    pub(super) fn word(&mut self, word: &str) -> bool {
        let mut ahead = self.clone();
        for unit in word.encode_utf16() {
            if ahead.peek() != Some(unit) {
                return false;
            }
            ahead.step();
        }
        *self = ahead;
        true
    }

    /// ロケール。
    ///
    /// # 契約
    /// - 後: [`Cursor::new`] に渡したロケール
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Locale)]
    pub(super) const fn locale(&self) -> Locale {
        self.locale
    }
}
