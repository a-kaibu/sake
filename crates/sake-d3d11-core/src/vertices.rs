//! 頂点の並び: 要素の並びを、頂点シェーダの入力と照らして写す。

use sake_num::{Absent, OrAbsent as _};
use core::num::NonZeroU32;
use super::describe::{Refused, Unmeasured};
use super::dxbc::Input;
use super::formats::support;
use super::unit::unit;
use super::draw::MOST_VERTICES;
use sake_save::Save;
use sake_ordered::BTreeMap;

/// D3D11_FORMAT_SUPPORT_IA_VERTEX_BUFFER。
const VERTEX: u32 = 2;

/// 前の要素の後ろに続ける位置 (D3D11_APPEND_ALIGNED_ELEMENT)。
const APPEND: u32 = u32::MAX;

/// 頂点バッファの口の数。
const SLOTS: u32 = 32;

/// 頂点の並びの、入力のレジスタに写す一つの要素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Place {
    /// 入力のレジスタ。
    #[save(1)]
    pub register: usize,
    /// DXGI_FORMAT。
    #[save(2)]
    pub format: u32,
    /// 頂点バッファの口。
    #[save(3)]
    pub slot: u32,
    /// 頂点の中の位置。
    #[save(4)]
    pub offset: u32,
    /// D3D11_INPUT_CLASSIFICATION。
    #[save(5)]
    pub class: u32,
    /// 一つの値を使うインスタンスの数 (InstanceDataStepRate)。0 は全てが初めの値。
    #[save(6, absent = 0)]
    pub rate: u32,
}

/// D3D11_INPUT_PER_INSTANCE_DATA。
const PER_INSTANCE: u32 = 1;

/// 描くインスタンスの数と、初めのインスタンス。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Instances {
    /// 数。
    #[save(1)]
    pub count: u32,
    /// 初めのインスタンス (StartInstanceLocation)。
    #[save(2)]
    pub first: u32,
}

impl Instances {
    /// インスタンスを指さない描画 (Draw・DrawIndexed)。
    pub const ONE: Self = Self { count: 1, first: 0 };
}

impl Instances {
    /// インスタンス一つが `count` 頂点の描画が、描ける大きさか。
    ///
    /// # 契約
    /// - 後: 頂点の数とインスタンスの数の積が [`MOST_VERTICES`] 以下なら真 @test(a_draw_fits_when_all_its_instances_do)
    ///
    /// 篩型で絞らない: どの数でも定まる (積があふれれば収まらない)
    #[must_use]
    pub fn fits(self, count: u32) -> bool {
        count.checked_mul(self.count).is_some_and(|total| total <= MOST_VERTICES)
    }
}

/// SV_VertexID を数える元。頂点の列の番号に [`Numbered::base`] を足すと SV_VertexID になる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numbered {
    /// 列の始まりの番号。
    pub first: u32,
    /// SV_VertexID に数えない分 (番号の無い描画の初めの頂点か、番号に足す値)。
    pub uncounted: u32,
}

impl Numbered {
    /// 列の番号に足す値。
    ///
    /// # 契約
    /// - 後: `first` から `uncounted` を引いた値 (2 の 32 乗で折り返す) @test(sake::guests d3d11instance::the_default_host_matches_windows) @test(vertex_numbers_leave_out_the_uncounted_part)
    ///
    /// 篩型で絞らない: どの値でも定まる
    #[must_use]
    pub const fn base(self) -> u32 {
        self.first.wrapping_sub(self.uncounted)
    }
}

/// D3D11_RESOURCE_MISC_DRAWINDIRECT_ARGS。
const MISC_INDIRECT: u32 = 0x10;

/// 間接の描画が引数を読む所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arguments {
    /// 引数のバッファの MiscFlags。
    pub misc: u32,
    /// 引数の位置。
    pub offset: u32,
    /// 番号の描画か。
    pub listed: bool,
}

impl Arguments {
    /// 読むバイト数。
    ///
    /// # 契約
    /// - 拒む: 引数のバッファの旗が無いか、位置が 4 の倍数でなければ `None`
    /// - 後: 番号の描画は 5 語、他は 4 語 @test(sake::guests d3d11instance::the_default_host_matches_windows) @test(indirect_arguments_are_read_from_marked_aligned_places)
    ///
    /// 篩型で絞らない: どの値でも定まる
    #[must_use]
    pub const fn read_len(self) -> Option<u32> {
        if self.misc & MISC_INDIRECT == 0 || !self.offset.is_multiple_of(4) {
            None
        } else if self.listed {
            Some(20)
        } else {
            Some(16)
        }
    }
}

/// 描いている一つのインスタンス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instance {
    /// 描画の初めのインスタンス。
    pub first: u32,
    /// 描画の中の番号 (SV_InstanceID)。
    pub number: u32,
}

impl Place {
    /// インスタンスごとの要素か。
    #[must_use]
    pub const fn per_instance(&self) -> bool {
        self.class == PER_INSTANCE
    }

    /// インスタンス `at` が読む、頂点バッファの中の記録の番号。
    ///
    /// # 契約
    /// - 後: 初めのインスタンスに、番号を進み方で割った商を足す。進み方 0 は初めのインスタンス @test(sake::guests d3d11instance::the_default_host_matches_windows) @test(records_advance_every_rate_instances)
    ///
    /// 篩型で絞らない: どの値でも定まる (和は 2 の 32 乗で折り返す)
    #[must_use]
    pub fn record(&self, at: Instance) -> u32 {
        if let Some(rate) = NonZeroU32::new(self.rate) {
            at.first.wrapping_add(at.number / rate)
        } else {
            at.first
        }
    }
}

/// 間接の描画の引数 (DrawInstancedIndirect の 4 語か、DrawIndexedInstancedIndirect の 5 語)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Indirect {
    /// インスタンス一つの頂点か番号の数。
    pub count: u32,
    /// インスタンス。
    pub instances: Instances,
    /// 初めの頂点か番号。
    pub start: u32,
    /// 番号に足す値 (番号の描画だけ。他は 0)。
    pub base: u32,
}

impl Indirect {
    /// 引数のバッファのバイトから読む。`listed` は番号の描画。
    ///
    /// # 契約
    /// - 拒む: 語が足りなければ `None`
    /// - 後: D3D11 の並びの通りの値 @test(sake::guests d3d11instance::the_default_host_matches_windows) @test(indirect_arguments_follow_the_layout)
    ///
    /// 篩型で絞らない: どのバイトでも定まる (足りなければ読まない)
    #[must_use]
    pub fn read(listed: bool, bytes: &[u8]) -> Option<Self> {
        let words = bytes.as_chunks::<4>().0;
        let word = |at: usize| words.get(at).copied().map(u32::from_le_bytes);
        let (base, first) = if listed { (word(3)?, word(4)?) } else { (0, word(3)?) };
        Some(Self { count: word(0)?, instances: Instances { count: word(1)?, first }, start: word(2)?, base })
    }
}

/// D3D11_INPUT_ELEMENT_DESC。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    /// 意味の名前。
    pub name: Vec<u8>,
    /// 意味の番号。
    pub index: u32,
    /// DXGI_FORMAT。
    pub format: u32,
    /// 頂点バッファの口。
    pub slot: u32,
    /// 頂点の中の位置。
    pub offset: u32,
    /// D3D11_INPUT_CLASSIFICATION。
    pub class: u32,
    /// 実体ごとの進み方。
    pub rate: u32,
}

impl Element {
    /// 一つの要素が単独で正しいか。
    ///
    /// # 契約
    /// - 後: 頂点バッファの形で、口が 32 未満、位置が 4 と形の大きさの小さい方の倍数、頂点ごとなら進み方が 0 なら真 @test(sake::guests d3d11shader::the_default_host_matches_windows)
    fn sound(&self) -> bool {
        let step = unit(self.format).map(|unit| unit.bytes.min(4)).absent(Absent::NotFound, 4);
        support(self.format) & VERTEX != 0
            && self.slot < SLOTS
            && (self.offset == APPEND || self.offset.is_multiple_of(step))
            && matches!((self.class, self.rate), (0, 0) | (1, _))
    }

    /// 同じ口の要素どうしの進め方が合うか。
    ///
    /// # 契約
    /// - 後: 口が違うか、頂点ごとか実体ごとかと進み方が同じなら真 @test(sake::guests d3d11shader::the_default_host_matches_windows)
    const fn agrees(&self, other: &Element) -> bool {
        self.slot != other.slot || self.class == other.class && self.rate == other.rate
    }

    /// 同じ意味か。
    ///
    /// # 契約
    /// - 後: 名前が大文字と小文字を区別せずに同じで、番号も同じなら真 @test(sake::guests d3d11shader::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    fn means(&self, name: &[u8], index: u32) -> bool {
        self.index == index && self.name.eq_ignore_ascii_case(name)
    }
}

/// 頂点の並びがシェーダの入力に合うか。
///
/// # 契約
/// - 拒む: 実機の拒む組は E_INVALIDARG、同じ意味が二つある並びと、同じ口で進み方だけが違う並びは `Unmeasured`
/// - 後: 頂点シェーダの、頂点バッファから来る入力の全てに要素がある @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどれでも (比べるだけ)
fn matching(inputs: &[Input], elements: &[Element]) -> Result<(), Refused> {
    let mut filled = true;
    for input in inputs {
        match source(input.system) {
            Source::Vertex => filled &= elements.iter().any(|element| element.means(&input.name, input.index)),
            Source::Counter => {}
            Source::Position => return Err(Refused::Bad),
            Source::Unmeasured => return Err(Refused::Unmeasured(Unmeasured::LayoutElements)),
        }
    }
    if !elements.iter().all(Element::sound) || !filled {
        return Err(Refused::Bad);
    }
    for (at, element) in elements.iter().enumerate() {
        for other in elements.iter().take(at) {
            if !element.agrees(other) && element.class != other.class {
                return Err(Refused::Bad);
            }
            if !element.agrees(other) || element.means(&other.name, other.index) {
                return Err(Refused::Unmeasured(Unmeasured::LayoutElements));
            }
        }
    }
    Ok(())
}

/// 頂点シェーダの入力の値の出どころ。
enum Source {
    /// 頂点バッファ (要素が要る)。
    Vertex,
    /// 装置が数える番号 (SV_VertexID・SV_PrimitiveID・SV_InstanceID)。
    Counter,
    /// SV_Position。画素の段の署名にだけ出て、Windows は並びを作らない (guest/d3d11shader.golden の signature-pixel)。
    Position,
    /// ほかのシステムの値。
    Unmeasured,
}

/// 入力の並びのシステムの値の番号 `system` (D3D_NAME) の出どころ。
///
/// # 契約
/// - 後: 0 は頂点バッファ、6・7・8 は装置の番号、1 は SV_Position、他は測っていない値 @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (分けるだけ)
const fn source(system: u32) -> Source {
    match system {
        0 => Source::Vertex,
        6..=8 => Source::Counter,
        1 => Source::Position,
        _ => Source::Unmeasured,
    }
}

/// 要素 `elements` のうち、シェーダの入力に写すもの。
///
/// # 契約
/// - 前: `matching` が受けた並び @caller
/// - 後: 入力ごとの要素。位置の決まっていない要素は、同じ口の前の要素の後ろの、4 と形の大きさの小さい方の倍数 @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどれでも (写すだけ)
#[flux_rs::spec(fn(&[Input], &[Element]) -> Vec<Place>)]
fn places(inputs: &[Input], elements: &[Element]) -> Vec<Place> {
    let mut ends = BTreeMap::new();
    let mut found = Vec::new();
    for element in elements {
        let size = unit(element.format).map(|unit| unit.bytes).absent(Absent::NotFound, 4);
        let end = ends.entry(element.slot).or_insert(0u32);
        let offset = if element.offset == APPEND { end.next_multiple_of(size.clamp(1, 4)) } else { element.offset };
        *end = offset.saturating_add(size);
        for input in inputs {
            if input.system == 0 && element.means(&input.name, input.index) {
                found.push(Place { register: input.register, format: element.format, slot: element.slot, offset, class: element.class, rate: element.rate });
            }
        }
    }
    found
}

/// 要素の並び `elements` を、頂点シェーダの入力 `inputs` に写す。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、同じ意味が二つある並びと、同じ口で進み方だけが違う並びは `Unmeasured`
/// - 後: 入力ごとの要素 @test(sake::guests d3d11shader::the_default_host_matches_windows) @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどれでも (照らして写すだけ)
///
/// # Errors
/// 合わない並び。
pub fn matched(inputs: &[Input], elements: &[Element]) -> Result<Vec<Place>, Refused> {
    matching(inputs, elements)?;
    Ok(places(inputs, elements))
}

#[cfg(test)]
mod tests;
