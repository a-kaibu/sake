//! SSSE3 と SSE4.1 の、二つの 128 ビットの値から一つを作る整数の命令 (XMM の形。計算は [`crate::sse::extended`])。
//! 即値を持つ命令は、即値も演算の一部にする。欄の幅の決まっている命令は、ある幅だけを選べる型にする。

/// 横に並ぶ二つの欄を足し引きする命令の欄の幅。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
    /// 16 ビット。
    Word,
    /// 32 ビット。
    Dword,
}

/// 足すか引くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    /// 和。
    Add,
    /// 差 (下の欄から上の欄を引く)。
    Subtract,
}

/// 符号を扱う命令 (PSIGN・PABS) の欄の幅。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    /// 8 ビット。
    Byte,
    /// 16 ビット。
    Word,
    /// 32 ビット。
    Dword,
}

/// PMOVSX・PMOVZX の、読む欄の幅と書く欄の幅。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widening {
    /// 8 ビットから 16 ビット。
    ByteToWord,
    /// 8 ビットから 32 ビット。
    ByteToDword,
    /// 8 ビットから 64 ビット。
    ByteToQword,
    /// 16 ビットから 32 ビット。
    WordToDword,
    /// 16 ビットから 64 ビット。
    WordToQword,
    /// 32 ビットから 64 ビット。
    DwordToQword,
}

/// 即値のビットで欄を選ぶ命令の欄の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// BLENDPS: 32 ビットの欄 4 つ。
    Singles,
    /// BLENDPD: 64 ビットの欄 2 つ。
    Doubles,
    /// PBLENDW: 16 ビットの欄 8 つ。
    Words,
}

/// PBLENDVB・BLENDVPS・BLENDVPD の欄の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// PBLENDVB: 8 ビット。
    Bytes,
    /// BLENDVPS: 32 ビット。
    Singles,
    /// BLENDVPD: 64 ビット。
    Doubles,
}

/// AES の一段の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AesRound {
    /// AESENC: 暗号化の段。
    Encrypt,
    /// AESENCLAST: 列を混ぜない、暗号化の最後の段。
    EncryptLast,
    /// AESDEC: 復号の段。
    Decrypt,
    /// AESDECLAST: 列を混ぜない、復号の最後の段。
    DecryptLast,
}

/// SSSE3 と SSE4.1 の整数の演算。一つ目のオペランドのレジスタへ結果を書く。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extended {
    /// PSHUFB: 二つ目の各バイトの下位 4 ビットで一つ目のバイトを選ぶ (最上位のビットが立てば 0)。
    ShuffleBytes,
    /// PHADDW・PHADDD・PHSUBW・PHSUBD: 隣り合う欄を足し引きする (下半分は一つ目、上半分は二つ目から)。
    Horizontal(Combine, Pair),
    /// PHADDSW・PHSUBSW: 16 ビットの欄を符号つきで飽和して足し引きする。
    HorizontalSaturating(Combine),
    /// PMADDUBSW: 一つ目の符号なしのバイトと二つ目の符号つきのバイトの積を二つずつ足し、16 ビットに飽和する。
    MulAddBytes,
    /// PSIGNB・PSIGNW・PSIGND: 二つ目の欄が負なら一つ目を引っくり返し、0 なら 0。
    Sign(Element),
    /// PMULHRSW: 16 ビットの符号つきの積を丸めた上位。
    MulHighRounded,
    /// PABSB・PABSW・PABSD: 二つ目の欄の絶対値。
    Absolute(Element),
    /// PALIGNR: 一つ目を上、二つ目を下に並べた 256 ビットを、即値のバイト数だけ下へずらした下位 128 ビット。
    AlignRight(u8),
    /// PMOVSX*: 二つ目の下位の欄を符号つきで広げる。
    SignExtend(Widening),
    /// PMOVZX*: 二つ目の下位の欄を符号なしで広げる。
    ZeroExtend(Widening),
    /// PMULDQ: 32 ビットの欄 0 と 2 の符号つきの積を 64 ビットで。
    MulWideSigned,
    /// PACKUSDW: 符号つきの 32 ビットを符号なしの 16 ビットに飽和して詰める。
    PackUnsignedWords,
    /// PHMINPOSUW: 二つ目の 16 ビットの欄の符号なしの最小を欄 0 に、その番号を欄 1 に置く。
    MinPosition,
    /// BLENDPS・BLENDPD・PBLENDW: 即値のビットが立つ欄を二つ目から取る。
    Blend(Blend, u8),
    /// MPSADBW: 4 バイトの差の絶対値の和を、位置をずらして 8 つ (即値が始めの位置を選ぶ)。
    SumsOfDifferences(u8),
    /// INSERTPS: 二つ目の 32 ビットの欄一つ (即値の上の 2 ビット。メモリのオペランドでは 0) を一つ目の欄 (次の 2 ビット) に置き、
    /// 下の 4 ビットが立つ欄を 0 にする。
    InsertSingle(u8),
    /// AESENC・AESENCLAST・AESDEC・AESDECLAST: 一つ目を状態、二つ目を段の鍵とする AES の一段。
    AesRound(AesRound),
    /// AESIMC: 二つ目に InvMixColumns を掛ける。
    AesInverseMix,
    /// AESKEYGENASSIST: 二つ目と即値の段の定数から、鍵の拡張の語を作る。
    AesKeyAssist(u8),
    /// PCLMULQDQ: 即値が選ぶ 64 ビット同士の、桁上がりの無い積。
    CarrylessMultiply(u8),
}

impl Extended {
    /// 二つ目のオペランドがメモリのとき読むバイト数。16 なら番地は 16 の倍数でなければならない。
    ///
    /// # 契約
    /// - 後: PMOVSX・PMOVZX は広げる前の欄を合わせた大きさ (8・4・2)、INSERTPS は 4、他は 16 @test(random_instructions_match_the_cpu)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{v: v <= 16})]
    pub const fn bytes(self) -> u8 {
        match self {
            Extended::InsertSingle(_) => 4,
            Extended::SignExtend(widening) | Extended::ZeroExtend(widening) => match widening {
                Widening::ByteToWord | Widening::WordToDword | Widening::DwordToQword => 8,
                Widening::ByteToDword | Widening::WordToQword => 4,
                Widening::ByteToQword => 2,
            },
            Extended::ShuffleBytes
            | Extended::Horizontal(..)
            | Extended::HorizontalSaturating(_)
            | Extended::MulAddBytes
            | Extended::Sign(_)
            | Extended::MulHighRounded
            | Extended::Absolute(_)
            | Extended::AlignRight(_)
            | Extended::MulWideSigned
            | Extended::PackUnsignedWords
            | Extended::MinPosition
            | Extended::Blend(..)
            | Extended::SumsOfDifferences(_)
            | Extended::AesRound(_)
            | Extended::AesInverseMix
            | Extended::AesKeyAssist(_)
            | Extended::CarrylessMultiply(_) => 16,
        }
    }
}
