//! シェーダーの語のレジスタ: 書く先と元の語の分け方と、誤りの文に出る成分の書き方。

/// レジスタの種類。番号は頂点シェーダーとピクセルシェーダーで分けて読む ([`super::Stage`] が決める)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum File {
    /// 一時レジスタ r。
    Temp,
    /// 入力 v。
    Input,
    /// 定数 c。
    Constant,
    /// 頂点シェーダーではアドレス a0、ピクセルシェーダーではテクスチャの座標 t。
    Address,
    /// 位置・霧・点の大きさ (oPos・oFog・oPts)。
    Raster,
    /// 頂点の色の出力 oD。
    Color,
    /// テクスチャの座標の出力 oT。
    Texcoord,
    /// 整数の定数 i。
    Integer,
    /// ピクセルの色の出力 oC。
    Pixel,
    /// ピクセルの深度の出力 oDepth。
    Depth,
    /// 標本化 s。
    Sampler,
}

/// 種類と番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Register {
    /// 種類。
    pub(super) file: File,
    /// 番号。
    pub(super) index: u32,
}

impl Register {
    /// レジスタの語 `word` の種類と番号。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない種類なら `None`
    /// - 後: 種類はビット 28 から 30 と、11 と 12 を上の 2 ビットにした番号、番号は下の 11 ビット @test(the_register_word_is_split) @kani(d3d9_register_words)
    ///
    /// 篩型で絞らない: 語はどの値でも (ビットを読むだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(super) const fn from_word(word: u32) -> Option<Register> {
        let file = match word >> 28 & 7 | word >> 8 & 0x18 {
            0 => File::Temp,
            1 => File::Input,
            2 => File::Constant,
            3 => File::Address,
            4 => File::Raster,
            5 => File::Color,
            6 => File::Texcoord,
            7 => File::Integer,
            8 => File::Pixel,
            9 => File::Depth,
            10 => File::Sampler,
            _ => return None,
        };
        Some(Register { file, index: word & 0x7FF })
    }
}

/// 命令の書く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Target {
    /// レジスタ。
    pub(super) register: Register,
    /// 書く成分 (0 でない)。
    pub(super) mask: u32,
    /// 0 から 1 への飽和 (_sat)。
    pub(super) saturate: bool,
}

impl Target {
    /// 書く先の語 `word`。
    ///
    /// # 契約
    /// - 拒む: 書く成分が無いか、飽和 (_sat) と精度 (_pp) の外の修飾・倍率・相対の番地があれば `None`
    /// - 後: 種類・番号・成分・飽和 @kani(d3d9_register_words)
    ///
    /// 篩型で絞らない: 語はどの値でも (ビットを読むだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(super) fn from_word(word: u32) -> Option<Target> {
        let mask = word >> 16 & 0xF;
        if word & 0x8FC0_E000 != 0x8000_0000 || mask == 0 {
            return None;
        }
        Some(Target { register: Register::from_word(word)?, mask, saturate: word & SATURATE != 0 })
    }
}

/// 書く先の語の飽和のビット。
const SATURATE: u32 = 1 << 20;

/// 入れ替えの、四つの成分をそのまま読む形。
const WHOLE: u32 = 0xE4;

/// 命令の読む元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Source {
    /// レジスタ。
    pub(super) register: Register,
    /// 成分の入れ替え (成分ごとに二ビット)。
    pub(super) swizzle: u32,
    /// 相対の番地か。
    pub(super) relative: bool,
    /// 符号を逆にして読むか。
    pub(super) negated: bool,
}

impl Source {
    /// 元の語 `word`。
    ///
    /// # 契約
    /// - 拒む: 符号の逆転の外の修飾があれば `None`
    /// - 後: 種類・番号・入れ替え・相対の番地・符号の逆転 @kani(d3d9_register_words)
    ///
    /// 篩型で絞らない: 語はどの値でも (ビットを読むだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(super) fn from_word(word: u32) -> Option<Source> {
        if word & 0x8E00_C000 != 0x8000_0000 {
            return None;
        }
        Some(Source { register: Register::from_word(word)?, swizzle: word >> 16 & 0xFF, relative: word & 0x2000 != 0, negated: word & 0x0100_0000 != 0 })
    }

    /// 四つの成分をそのまま読むか。
    ///
    /// # 契約
    /// - 後: 入れ替えが .xyzw なら真 @test(the_swizzle_picks_the_read_components)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn straight(&self) -> bool {
        self.swizzle == WHOLE
    }

    /// 一つの成分を四つに並べたか。
    ///
    /// # 契約
    /// - 後: 入れ替えが .xxxx・.yyyy・.zzzz・.wwww なら真 @test(the_swizzle_picks_the_read_components)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn replicated(&self) -> bool {
        matches!(self.swizzle, 0x00 | 0x55 | 0xAA | 0xFF)
    }

    /// 位置 `places` の入れ替えが指す成分の集まり。
    ///
    /// # 契約
    /// - 後: 下の 4 ビットの集まり @test(the_swizzle_picks_the_read_components)
    ///
    /// 篩型で絞らない: 位置はどの値でも (下の 4 ビットだけを見る)
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    pub(super) const fn components(&self, places: u32) -> u32 {
        let [x, y, z, w] = self.picks();
        (if places & 1 != 0 { 1 << x } else { 0 }) | (if places & 2 != 0 { 1 << y } else { 0 }) | (if places & 4 != 0 { 1 << z } else { 0 }) | (if places & 8 != 0 { 1 << w } else { 0 })
    }

    /// 四つの位置の指す成分の番号。
    ///
    /// # 契約
    /// - 後: 入れ替えの二ビットずつ @test(the_swizzle_picks_the_read_components)
    #[flux_rs::spec(fn(&Self) -> [u32{v: v < 4}; 4])]
    const fn picks(&self) -> [u32; 4] {
        [self.swizzle % 4, (self.swizzle >> 2) % 4, (self.swizzle >> 4) % 4, (self.swizzle >> 6) % 4]
    }

    /// 誤りの文の入れ替えの書き方 (".rrgg/xxyy")。
    ///
    /// # 契約
    /// - 後: 色の名前の四つと、座標の名前の四つ @test(sake::guests d3d9rule::the_default_host_matches_windows)
    pub(super) fn swizzle_text(&self) -> String {
        let named = |[x, y, z, w]: [char; 4]| self.picks().map(|pick| match pick {
            0 => x,
            1 => y,
            2 => z,
            _ => w,
        }).iter().collect::<String>();
        format!(".{}/{}", named(['r', 'g', 'b', 'a']), named(['x', 'y', 'z', 'w']))
    }
}

/// 誤りの文の、成分 `marked` に `*` を付けた四つの名前。
///
/// # 契約
/// - 後: 名前の順に空白で区切り、`marked` の成分の前だけに `*` @test(sake::guests d3d9rule::the_default_host_matches_windows)
///
/// 篩型で絞らない: 集まりはどの値でも (下の 4 ビットだけを見る)
#[flux_rs::spec(fn([&str; 4], u32) -> String)]
pub(super) fn starred(names: [&str; 4], marked: u32) -> String {
    let [x, y, z, w] = names;
    [(1, x), (2, y), (4, z), (8, w)].map(|(bit, name)| if marked & bit == 0 { name.to_owned() } else { format!("*{name}") }).join(" ")
}

/// 誤りの文の、成分の集まり `marked` の数に合う語尾。
///
/// # 契約
/// - 後: 一つなら空、他は "s" @test(sake::guests d3d9rule::the_default_host_matches_windows)
///
/// 篩型で絞らない: 集まりはどの値でも (数えるだけ)
#[flux_rs::spec(fn(u32) -> &str)]
pub(super) const fn plural(marked: u32) -> &'static str {
    if marked.is_power_of_two() { "" } else { "s" }
}
