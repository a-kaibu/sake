//! ゲストのメモリの中の根の署名の記述 (D3D12_VERSIONED_ROOT_SIGNATURE_DESC と版ごとの構造体) の並び。

use super::{Asked, Body, DESCRIPTOR_UNFLAGGED, Descriptor, Parameter, Range, Root, Sampler, Version};

/// 版の欄の大きさ (その後に D3D12_ROOT_SIGNATURE_DESC)。
pub(in crate::win::d3d12) const VERSION_LEN: u32 = 4;
/// 版と D3D12_ROOT_SIGNATURE_DESC の大きさ。
const HEAD_LEN: u32 = 24;
/// D3D12_ROOT_PARAMETER の大きさ (どの版も同じ)。
pub(in crate::win::d3d12) const PARAMETER_LEN: u32 = 20;
/// D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE。
const TABLE: u32 = 0;
/// D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS。
const CONSTANTS: u32 = 1;

impl Version {
    /// 記述子の範囲の構造体の大きさ。
    ///
    /// # 契約
    /// - 後: 旗のある版は 24、無い版は 20 @test(sake::guests d3d12back::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(in crate::win::d3d12) const fn range_len(self) -> u32 {
        if self.flagged() { 24 } else { 20 }
    }

    /// 静的なサンプラーの構造体の大きさ。
    ///
    /// # 契約
    /// - 後: 旗のある版は 56、無い版は 52 @test(sake::guests d3d12back::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(in crate::win::d3d12) const fn sampler_len(self) -> u32 {
        if self.sampler_flagged() { 56 } else { 52 }
    }
}

/// ゲストの渡したパラメーターの頭。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win::d3d12) enum Head {
    /// 表: 範囲の数と番地 (中身は別に読む)。
    Table {
        /// NumDescriptorRanges。
        count: u32,
        /// pDescriptorRanges。
        at: u32,
    },
    /// 表の他 (構造体の中に全部ある)。
    Whole(Asked),
}

/// 版 `version` のパラメーターの構造体の 5 語 `words` の見える段と頭。
///
/// # 契約
/// - 後: 旗の無い版の記述子には 1.1 の意味の旗を付ける。知らない種類はその番号 @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの構造体はどの値でも
#[flux_rs::spec(fn([u32; 5], Version) -> (u32, Head))]
pub(in crate::win::d3d12) const fn head(words: [u32; 5], version: Version) -> (u32, Head) {
    let [kind, first, second, third, visibility] = words;
    let head = match (kind, Descriptor::of(kind)) {
        (TABLE, _) => Head::Table { count: first, at: second },
        (CONSTANTS, _) => Head::Whole(Ok(Body::Constants { reg: first, space: second, count: third })),
        (_, Some(kind)) => Head::Whole(Ok(Body::Descriptor { kind, reg: first, space: second, flags: if version.flagged() { third } else { DESCRIPTOR_UNFLAGGED } })),
        (_, None) => Head::Whole(Err(kind)),
    };
    (visibility, head)
}

/// 版 `version` の範囲の構造体の並び `bytes`。
///
/// # 契約
/// - 後: 旗の無い版の範囲には 1.1 の意味の旗を付ける @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの構造体はどの値でも
#[flux_rs::spec(fn(&[u8], Version) -> Vec<Range>)]
pub(in crate::win::d3d12) fn ranges(bytes: &[u8], version: Version) -> Vec<Range> {
    let mut found = Vec::new();
    for row in bytes.chunks_exact(crate::guest::host_len(version.range_len())) {
        let [kind, count, base, space, fifth, sixth] = words(row);
        let (flags, offset) = if version.flagged() { (fifth, sixth) } else { (Range::unflagged(kind), fifth) };
        found.push(Range { kind, count, base, space, flags, offset });
    }
    found
}

/// 版 `version` の静的なサンプラーの構造体の並び `bytes`。
///
/// # 契約
/// - 後: 旗の無い版のサンプラーの旗は 0 @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの構造体はどの値でも
#[flux_rs::spec(fn(&[u8], Version) -> Vec<Sampler>)]
pub(in crate::win::d3d12) fn samplers(bytes: &[u8], version: Version) -> Vec<Sampler> {
    let mut found = Vec::new();
    for row in bytes.chunks_exact(crate::guest::host_len(version.sampler_len())) {
        let [flags] = words(row.get(52..).unwrap_or(&[]));
        found.push(Sampler::of(words(row), flags));
    }
    found
}

/// `bytes` の先頭の `N` 語 (足りない所は 0)。
///
/// # 契約
/// - 後: 小さい桁からの語 @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも
#[flux_rs::spec(fn(&[u8]) -> [u32; _])]
pub(in crate::win::d3d12) fn words<const N: usize>(bytes: &[u8]) -> [u32; N] {
    let mut words = [0; N];
    for (word, four) in words.iter_mut().zip(bytes.as_chunks().0) {
        *word = u32::from_le_bytes(*four);
    }
    words
}

/// 番地 `base` に置く、版 `version` の記述の全体 (版、記述、パラメーター、サンプラー、範囲の順)。
///
/// # 契約
/// - 拒む: 番地が 32 ビットに収まらなければ `None`
/// - 後: 大きさは `base` によらない。0 個の並びの番地は NULL。版に無い旗は書かない @test(sake::guests d3d12back::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (確かめるだけ)
#[flux_rs::spec(fn(&Root<Body>, Version, u32) -> Option<Vec<u8>>)]
pub(in crate::win::d3d12) fn laid(root: &Root<Body>, version: Version, base: u32) -> Option<Vec<u8>> {
    let count = u32::try_from(root.parameters.len()).ok()?;
    let sampler_count = u32::try_from(root.samplers.len()).ok()?;
    let parameters = base.checked_add(HEAD_LEN)?;
    let samplers = parameters.checked_add(count.checked_mul(PARAMETER_LEN)?)?;
    let mut end = samplers.checked_add(sampler_count.checked_mul(version.sampler_len())?)?;
    let mut words = vec![version.number(), count, if count == 0 { 0 } else { parameters }, sampler_count, if sampler_count == 0 { 0 } else { samplers }, root.flags];
    let mut tail = Vec::new();
    for Parameter { visibility, body } in &root.parameters {
        let [kind, first, second, third] = match body {
            Body::Table(ranges) => {
                let count = u32::try_from(ranges.len()).ok()?;
                let at = end;
                end = end.checked_add(count.checked_mul(version.range_len())?)?;
                for range in ranges {
                    range_words(range, version, &mut tail);
                }
                [TABLE, count, if count == 0 { 0 } else { at }, 0]
            }
            Body::Constants { reg, space, count } => [CONSTANTS, *reg, *space, *count],
            Body::Descriptor { kind, reg, space, flags } => [kind.number(), *reg, *space, if version.flagged() { *flags } else { 0 }],
        };
        words.extend([kind, first, second, third, *visibility]);
    }
    for sampler in &root.samplers {
        words.extend(sampler.words());
        if version.sampler_flagged() {
            words.push(sampler.flags);
        }
    }
    words.append(&mut tail);
    Some(bytes_of(&words))
}

/// 版 `version` の範囲の語を `out` に足す。
///
/// # 契約
/// - 後: 旗のある版は旗を位置の前に置く @test(sake::guests d3d12root::the_default_host_matches_windows)
/// - 変える: out
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 欄はどの値でも (写すだけ)
#[flux_rs::spec(fn(&Range, Version, &mut Vec<u32>))]
pub(super) fn range_words(range: &Range, version: Version, out: &mut Vec<u32>) {
    out.extend([range.kind, range.count, range.base, range.space]);
    if version.flagged() {
        out.push(range.flags);
    }
    out.push(range.offset);
}

/// 語の並びの小さい桁からのバイト。
///
/// # 契約
/// - 後: 一語 4 バイト @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (写すだけ)
#[flux_rs::spec(fn(&[u32]) -> Vec<u8>)]
pub(super) fn bytes_of(words: &[u32]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for word in words {
        bytes.extend(word.to_le_bytes());
    }
    bytes
}
