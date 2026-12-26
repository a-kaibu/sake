//! 頂点の形 (D3DFVF) と、同じ並びの頂点の宣言の要素。
//!
//! 実機 (guest/d3d9own.golden): SetFVF は同じ並びの宣言を据え、SetVertexDeclaration は宣言と同じ FVF (無ければ 0) を GetFVF に見せる。

/// D3DVERTEXELEMENT9 の二語 (流れと始まり、型と方法と使い道と番号)。
pub type Element = [u32; 2];

/// D3DDECL_END。
pub const END: Element = [0xFF, 0x11];

/// 位置の形のビット (D3DFVF_POSITION_MASK)。
const POSITION: u32 = 0x400E;
/// D3DFVF_XYZ。
const XYZ: u32 = 0x002;
/// D3DFVF_XYZRHW。
const XYZRHW: u32 = 0x004;
/// D3DFVF_XYZW。
const XYZW: u32 = 0x4002;
/// D3DFVF_XYZB1。
const XYZB1: u32 = 0x006;
/// D3DFVF_XYZB2。
const XYZB2: u32 = 0x008;
/// D3DFVF_XYZB5。
const XYZB5: u32 = 0x00E;
/// D3DFVF_LASTBETA_UBYTE4。
const LAST_BYTES: u32 = 0x1000;
/// D3DFVF_LASTBETA_D3DCOLOR。
const LAST_COLOR: u32 = 0x8000;
/// D3DFVF_RESERVED2。実機は霧の値を一つ置く。
const FOG: u32 = 0x2000;

/// 要素の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Type {
    /// 一つから四つの単精度 (D3DDECLTYPE_FLOAT1 から FLOAT4)。
    Floats(u32),
    /// D3DDECLTYPE_D3DCOLOR。
    Color,
    /// D3DDECLTYPE_UBYTE4。
    Bytes,
}

impl Type {
    /// D3DDECLTYPE の値。
    ///
    /// # 契約
    /// - 後: FLOAT1 から 4 は 0 から 3、色は 4、四つのバイトは 5 @test(sake::guests d3d9own::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 単精度の個数はどの値でも (引くか掛けて抑えるだけ)
    const fn word(self) -> u32 {
        match self {
            Type::Floats(count) => count.saturating_sub(1),
            Type::Color => 4,
            Type::Bytes => 5,
        }
    }

    /// バイト数。
    ///
    /// # 契約
    /// - 後: 単精度は一つ四バイト、色と四つのバイトは四バイト @test(sake::guests d3d9own::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 単精度の個数はどの値でも (引くか掛けて抑えるだけ)
    const fn bytes(self) -> u32 {
        match self {
            Type::Floats(count) => count.saturating_mul(4),
            Type::Color | Type::Bytes => 4,
        }
    }
}

/// 要素の使い道 (D3DDECLUSAGE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Usage {
    /// 位置。
    Position,
    /// 混ぜる重み。
    Weight,
    /// 混ぜる行列の番号。
    Indices,
    /// 法線。
    Normal,
    /// 点の大きさ。
    PointSize,
    /// テクスチャの座標。
    Texture,
    /// 変換した位置。
    Transformed,
    /// 色。
    Color,
    /// 霧。
    Fog,
}

impl Usage {
    /// 使い道の番号。
    ///
    /// # 契約
    /// - 後: D3DDECLUSAGE の番号 @test(sake::guests d3d9own::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (決まった番号を返すだけ)
    const fn number(self) -> u32 {
        match self {
            Usage::Position => 0,
            Usage::Weight => 1,
            Usage::Indices => 2,
            Usage::Normal => 3,
            Usage::PointSize => 4,
            Usage::Texture => 5,
            Usage::Transformed => 9,
            Usage::Color => 10,
            Usage::Fog => 11,
        }
    }
}

/// 流れ 0 の、すき間の無い要素の並び。
#[derive(Debug, Default)]
struct Layout {
    /// 要素。
    elements: Vec<Element>,
    /// 次の要素の始まり。
    at: u32,
}

impl Layout {
    /// 型 `kind` で使い道 `usage` の `index` 番の要素を後ろに足す。
    ///
    /// # 契約
    /// - 後: 要素は今の終わりから始まり、終わりは型のバイト数だけ後ろ @test(sake::guests d3d9own::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (語に詰めるだけ)
    #[flux_rs::spec(fn(&mut Self, Type, Usage, u32))]
    fn push(&mut self, kind: Type, usage: Usage, index: u32) {
        self.elements.push([self.at << 16, kind.word() | usage.number() << 16 | index << 24]);
        self.at = self.at.saturating_add(kind.bytes());
    }
}

/// `index` 番のテクスチャの座標の数。
///
/// # 契約
/// - 後: 二ビットの符号 0・1・2・3 は 2・3・4・1 個で、符号の無い 8 番からは 2 個 @test(sake::guests d3d9own::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形はどの値でも (全ての語で定まる)
const fn coordinates(fvf: u32, index: u32) -> u32 {
    if index > 7 {
        return 2;
    }
    match fvf >> 16 >> index.saturating_mul(2) & 3 {
        0 => 2,
        1 => 3,
        2 => 4,
        _ => 1,
    }
}

/// 頂点の形 `fvf` と同じ並びの要素 (終わりを含まない)。
///
/// # 契約
/// - 拒む: 実機で並びを測っていない形なら `None`
/// - 後: 位置・重み・行列の番号・法線・点の大きさ・色・テクスチャの座標の順の、流れ 0 のすき間の無い要素 @test(sake::guests d3d9own::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形はどの値でも (全ての語で定まる)
#[must_use]
pub fn elements_of(fvf: u32) -> Option<Vec<Element>> {
    let mut layout = Layout::default();
    let place = fvf & POSITION;
    let last = match fvf & (LAST_BYTES | LAST_COLOR) {
        LAST_BYTES => Some(Type::Bytes),
        LAST_COLOR => Some(Type::Color),
        0 => None,
        _ if (XYZB1..=XYZB5).contains(&place) => return None,
        _ => None,
    };
    match place {
        // 知らない位置の形は、位置の要素を持たない。
        0 | 0x4004 => {}
        XYZ => layout.push(Type::Floats(3), Usage::Position, 0),
        XYZRHW => layout.push(Type::Floats(4), Usage::Transformed, 0),
        XYZW => layout.push(Type::Floats(4), Usage::Position, 0),
        // 実機は重みと行列の番号の型をこの組だけ入れ替える。
        XYZB2 if last == Some(Type::Color) => {
            layout.push(Type::Floats(3), Usage::Position, 0);
            layout.push(Type::Color, Usage::Weight, 0);
            layout.push(Type::Bytes, Usage::Indices, 0);
        }
        XYZB1..=XYZB5 => {
            layout.push(Type::Floats(3), Usage::Position, 0);
            let betas = (place >> 1).saturating_sub(2);
            // 五つ目の重みは、型を決めなければ単精度のままの行列の番号になる。
            let indices = last.or((betas == 5).then_some(Type::Floats(1)));
            let weights = if indices.is_some() { betas.saturating_sub(1) } else { betas };
            if weights != 0 {
                layout.push(Type::Floats(weights), Usage::Weight, 0);
            }
            if let Some(kind) = indices {
                layout.push(kind, Usage::Indices, 0);
            }
        }
        _ => return None,
    }
    if fvf & FOG != 0 {
        // 霧と他の要素の順は測っていない。
        if fvf & 0xFF0 != 0 {
            return None;
        }
        layout.push(Type::Floats(1), Usage::Fog, 0);
    }
    for (bit, kind, usage, index) in [(0x10, Type::Floats(3), Usage::Normal, 0), (0x20, Type::Floats(1), Usage::PointSize, 0), (0x40, Type::Color, Usage::Color, 0), (0x80, Type::Color, Usage::Color, 1)] {
        if fvf & bit != 0 {
            layout.push(kind, usage, index);
        }
    }
    for index in 0..fvf >> 8 & 0xF {
        layout.push(Type::Floats(coordinates(fvf, index)), Usage::Texture, index);
    }
    Some(layout.elements)
}

/// 要素の並び `elements` と同じ頂点の形。
///
/// # 契約
/// - 後: [`elements_of`] が同じ並びになる形。無ければ 0 @test(sake::guests d3d9own::the_default_host_matches_windows) @test(a_form_and_its_elements_agree)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
pub fn form_of(elements: &[Element]) -> u32 {
    let (mut place, mut betas, mut rest, mut textures) = (0u32, 0u32, 0u32, 0u32);
    let mut weight = None;
    for [_, form] in elements {
        let [kind, _, usage, index] = form.to_le_bytes();
        match (usage, index) {
            (0, _) => place = if kind == 3 { XYZW } else { XYZ },
            (9, _) => place = XYZRHW,
            (1, _) => {
                weight = Some(kind);
                betas = betas.saturating_add(if kind == 4 { 1 } else { u32::from(kind).saturating_add(1) });
            }
            (2, _) => {
                betas = betas.saturating_add(1);
                rest |= match kind {
                    4 => LAST_COLOR,
                    5 if weight == Some(4) => LAST_COLOR,
                    5 => LAST_BYTES,
                    _ => 0,
                };
            }
            (3, _) => rest |= 0x10,
            (4, _) => rest |= 0x20,
            (11, _) => rest |= FOG,
            (10, 0) => rest |= 0x40,
            (10, _) => rest |= 0x80,
            (5, _) => {
                let code = match kind {
                    0 => 3,
                    1 => 0,
                    2 => 1,
                    _ => 2,
                };
                if textures < 8 {
                    rest |= code << textures.saturating_mul(2).saturating_add(16);
                }
                textures = textures.saturating_add(1);
            }
            _ => {}
        }
    }
    if betas != 0 {
        place = betas.saturating_add(2) << 1 & XYZB5;
    }
    let fvf = place | rest | (textures & 0xF) << 8;
    if elements_of(fvf).is_some_and(|same| same == elements) { fvf } else { 0 }
}

/// `words` 語の頂点の宣言の要素の数。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 二語で一つ。余りの語は数えない @test(two_words_make_an_element)
///
/// 篩型で絞らない: どの数でも (収まらなければ拒む)
#[must_use]
pub fn element_count(words: usize) -> Option<u32> {
    u32::try_from(words.div_euclid(2)).ok()
}

#[cfg(test)]
mod tests;
