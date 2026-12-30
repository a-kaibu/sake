//! 根の署名の性質。ゲストも装置も動かさず、検査を通る記述を作って、塊と構造体を往復させる。

use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_shader::dxbc::assemble;

use super::desc::{self, Head, PARAMETER_LEN};
use super::rts0;
use super::verify::{Fault, Warning, verify};
use super::{Body, DESCRIPTOR_UNFLAGGED, Descriptor, Elements, Layout, Parameter, Range, Root, Sampler, Version};

/// 版。
pub(crate) fn version() -> impl Strategy<Value = Version> {
    prop_oneof![Just(Version::V10), Just(Version::V11), Just(Version::V12)]
}

/// サンプラーではない範囲の種類 (SRV・UAV・CBV) と、その版で表せる旗。
fn range() -> impl Strategy<Value = Range> {
    (0u32..3, 1u32..4, any::<u16>(), prop_oneof![Just(0), Just(1), Just(2), Just(4), Just(8), Just(0x1_0000)])
        .prop_map(|(kind, count, base, flags)| Range { kind, count, base: base.into(), space: 0, flags, offset: u32::MAX })
}

/// 中身。登録の空間は [`numbered`] が振る。
fn body() -> impl Strategy<Value = Body> {
    let descriptor = prop_oneof![Just(Descriptor::Cbv), Just(Descriptor::Srv), Just(Descriptor::Uav)];
    prop_oneof![
        vec(range(), 0..4).prop_map(Body::Table),
        (any::<u32>(), prop_oneof![1 => Just(0), 4 => any::<u32>()]).prop_map(|(reg, count)| Body::Constants { reg, space: 0, count }),
        (descriptor, any::<u32>(), prop_oneof![Just(0), Just(2), Just(4), Just(8)]).prop_map(|(kind, reg, flags)| Body::Descriptor { kind, reg, space: 0, flags }),
    ]
}

/// 検査を通るサンプラー (旗は無し)。
fn sampler() -> impl Strategy<Value = Sampler> {
    (prop_oneof![Just(0u32), Just(0x15), Just(0x55)], [1u32..6, 1u32..6, 1u32..6], 0u32..17, any::<u32>(), 0u32..8).prop_map(|(filter, address, anisotropy, reg, visibility)| Sampler {
        filter,
        address,
        bias: 0,
        anisotropy,
        comparison: 0,
        border: 0,
        min_lod: 0,
        max_lod: f32::MAX.to_bits(),
        reg,
        space: 0,
        visibility,
        flags: 0,
    })
}

/// 中身と範囲とサンプラーに別々の空間を振る。重なりが無くなり、どの記述も検査を通る。
fn numbered(mut root: Root<Body>) -> Root<Body> {
    let mut space = 0u32..;
    for parameter in &mut root.parameters {
        match &mut parameter.body {
            Body::Table(ranges) => {
                for range in ranges {
                    range.space = space.next().unwrap_or_default();
                }
            }
            Body::Constants { space: own, .. } | Body::Descriptor { space: own, .. } => *own = space.next().unwrap_or_default(),
        }
    }
    for sampler in &mut root.samplers {
        sampler.space = space.next().unwrap_or_default();
    }
    root
}

/// 検査を通る記述。
pub(crate) fn accepted() -> impl Strategy<Value = Root<Body>> {
    (vec((0u32..8, body()), 0..5), vec(sampler(), 0..3), 0u32..0x80)
        .prop_map(|(parameters, samplers, flags)| numbered(Root { parameters: parameters.into_iter().map(|(visibility, body)| Parameter { visibility, body }).collect(), samplers, flags }))
}

/// 記述を、ゲストが渡した形 (知らない種類の無いもの) にする。
fn asked(root: &Root<Body>) -> Root<super::Asked> {
    Root { parameters: root.parameters.iter().map(|parameter| Parameter { visibility: parameter.visibility, body: Ok(parameter.body.clone()) }).collect(), samplers: root.samplers.clone(), flags: root.flags }
}

/// 版 `version` で書けるものだけを残し、読む側が旗の無い版に付ける旗を付ける。
fn kept(mut root: Root<Body>, version: Version) -> Root<Body> {
    if !version.flagged() {
        for parameter in &mut root.parameters {
            match &mut parameter.body {
                Body::Table(ranges) => {
                    for range in ranges {
                        range.flags = Range::unflagged(range.kind);
                    }
                }
                Body::Descriptor { flags, .. } => *flags = DESCRIPTOR_UNFLAGGED,
                Body::Constants { .. } => {}
            }
        }
    }
    root
}

/// `root` を版 `version` の塊にする。
pub(crate) fn blob(root: &Root<Body>, version: Version) -> Vec<u8> {
    let verified = verify(asked(root)).expect("検査を通る記述");
    let part = rts0::encode(&verified, version).expect("32 ビットに収まる");
    assemble(&[(rts0::TAG, &part)]).expect("32 ビットに収まる")
}

/// 番地 `base` に置いた構造体 `laid` を、`d3d12.dll` の入口と同じ順で読み戻す。
fn read_back(laid: &[u8], base: u32, version: Version) -> Root<super::Asked> {
    let from = |at: u32, count: u32, each: u32| {
        let start = sake_num::host_len(at.wrapping_sub(base));
        let len = sake_num::host_len(count.checked_mul(each).expect("塊の中"));
        if len == 0 { &[] } else { laid.get(start..).and_then(|rest| rest.get(..len)).expect("塊の中") }
    };
    let [_, count, parameter_at, sampler_count, sampler_at, flags] = desc::words(laid);
    let parameters = from(parameter_at, count, PARAMETER_LEN)
        .chunks_exact(sake_num::host_len(PARAMETER_LEN))
        .map(|row| {
            let (visibility, head) = desc::head(desc::words(row), version);
            let body = match head {
                Head::Table { count, at } => Ok(Body::Table(desc::ranges(from(at, count, version.range_len()), version))),
                Head::Whole(body) => body,
            };
            Parameter { visibility, body }
        })
        .collect();
    Root { parameters, samplers: desc::samplers(from(sampler_at, sampler_count, version.sampler_len()), version), flags }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_serialized_signature_reads_back(root in accepted(), version in version(), place in any::<u32>()) {
        let container = blob(&root, version);
        prop_assert_eq!(rts0::decode(&container, place), Ok((version, kept(root, version))));
    }

    #[test]
    fn the_structures_read_back(root in accepted(), version in version(), base in 1u32..0x7000_0000) {
        let laid = desc::laid(&root, version, base).expect("32 ビットに収まる");
        prop_assert_eq!(read_back(&laid, base, version), asked(&kept(root, version)));
    }

    #[test]
    fn a_damaged_container_is_refused_or_read(root in accepted(), version in version(), at in any::<usize>(), byte in any::<u8>(), cut in any::<usize>(), place in any::<u32>()) {
        let mut container = blob(&root, version);
        let len = container.len();
        if let Some(slot) = at.checked_rem(len).and_then(|at| container.get_mut(at)) {
            *slot = byte;
        }
        container.truncate(cut.checked_rem(len).unwrap_or_default().saturating_add(1));
        // 壊れた塊は、読めても読めなくても落ちない。
        if let Ok((read, root)) = rts0::decode(&container, place) {
            prop_assert!(desc::laid(&root, read, 1).is_some());
        }
    }

    #[test]
    fn two_bindings_of_one_register_overlap(root in accepted(), reg in any::<u32>()) {
        let mut root = root;
        for _ in 0..2 {
            root.parameters.push(Parameter { visibility: 0, body: Body::Constants { reg, space: u32::MAX, count: 1 } });
        }
        prop_assert!(verify(asked(&root)).is_err());
    }
}

/// 誤りを一つだけ入れる所。
#[derive(Clone, Copy, Debug)]
enum Spot {
    Visibility(u32),
    RootFlags(u32),
    Address(usize),
    Anisotropy(u32),
    MinLod(u32),
    /// 同じ登録をもう一度使う。
    Twice,
}

fn spot() -> impl Strategy<Value = Spot> {
    prop_oneof![
        (8u32..).prop_map(Spot::Visibility),
        (0x1000u32..).prop_map(Spot::RootFlags),
        (0usize..3).prop_map(Spot::Address),
        (17u32..).prop_map(Spot::Anisotropy),
        (0x7F80_0001u32..0x8000_0000).prop_map(Spot::MinLod),
        Just(Spot::Twice),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 一つだけ入れた誤りの文は、誤った値と、それがある番号を書く。根とパラメーターの文だけが改行で終わる。
    #[test]
    fn a_fault_names_the_damaged_value(mut root in accepted(), spot in spot(), sampler in sampler(), reg in any::<u32>()) {
        root.samplers.clear();
        let parameters = root.parameters.len();
        let mut samplers = vec![sampler];
        let (named, line) = match spot {
            Spot::Visibility(value) => {
                root.parameters.push(Parameter { visibility: value, body: Body::Constants { reg, space: 1000, count: 1 } });
                (format!("value {value} (root parameter [{parameters}])"), true)
            }
            Spot::RootFlags(flags) => {
                root.flags |= flags;
                (format!("root signature flags {:x}", root.flags), true)
            }
            Spot::Address(axis) => {
                samplers[0].address[axis] = 0;
                (format!("Address{} unrecognized", ["U", "V", "W"][axis]), false)
            }
            Spot::Anisotropy(value) => {
                samplers[0].anisotropy = value;
                (format!("{} specified", value.cast_signed()), false)
            }
            Spot::MinLod(bits) => {
                samplers[0].min_lod = bits;
                ("1.#QNAN0 specified".to_owned(), false)
            }
            Spot::Twice => {
                let twice = Parameter { visibility: 0, body: Body::Constants { reg, space: 1000, count: 1 } };
                root.parameters.extend([twice.clone(), twice]);
                (format!("(root parameter [{}], visibility ALL) overlaps with another shader register range (root parameter [{parameters}], visibility ALL)", parameters.saturating_add(1)), true)
            }
        };
        samplers[0].space = 2000;
        root.samplers = samplers;
        let fault: Fault = match verify(asked(&root)) {
            Err(fault) => fault,
            Ok(_) => return Err(proptest::test_runner::TestCaseError::fail("誤りを見落とした")),
        };
        let text = fault.text();
        prop_assert!(text.contains(&named), "{text} に {named} が無い");
        prop_assert_eq!(text.ends_with('\n'), line);
    }

    /// 空の定数が一つでもあれば、通しはするが、欄の名前を挙げて知らせる。
    #[test]
    fn empty_constants_are_warned_about(root in accepted()) {
        let empty = root.parameters.iter().any(|parameter| matches!(parameter.body, Body::Constants { count: 0, .. }));
        let verified = verify(asked(&root));
        let warning = verified.ok().and_then(|verified| verified.warning());
        prop_assert_eq!(warning.is_some(), empty);
        prop_assert!(warning.map(Warning::text).is_none_or(|text| text.contains("Num32BitValues") && text.ends_with('\n')));
    }

    /// 旗を持つサンプラーは、持たないものより一語長く、塊の版の番号の大きいものだけにある。
    #[test]
    fn only_the_newest_version_keeps_sampler_flags(version in version(), flag in 0u32..4) {
        let mut sampler = Sampler { filter: 0, address: [1; 3], bias: 0, anisotropy: 0, comparison: 0, border: 0, min_lod: 0, max_lod: 0, reg: 0, space: 0, visibility: 0, flags: flag };
        let root = Root { parameters: Vec::new(), samplers: vec![sampler], flags: 0 };
        let laid = desc::laid(&root, version, 0x1000).expect("32 ビットに収まる");
        if version != Version::V12 {
            sampler.flags = 0;
        }
        prop_assert_eq!(version.sampler_flagged(), version == Version::V12);
        prop_assert_eq!(read_back(&laid, 0x1000, version).samplers, vec![sampler]);
    }
}

proptest! {
    #[test]
    fn three_descriptions_are_laid_end_to_end(first in any::<u32>(), second in 0u32..4096, third in any::<u32>(), block in any::<u32>()) {
        let sizes = [first, second, third];
        let wide: Vec<u64> = sizes.iter().map(|&size| u64::from(size)).collect();
        let layout = Layout::of(sizes.map(|size| usize::try_from(size).unwrap()));
        prop_assert_eq!(layout.map(|layout| u64::from(layout.len)), Some(wide.iter().fold(0u64, |sum, &size| sum.saturating_add(size))).filter(|&sum| u32::try_from(sum).is_ok()));
        if let Some(layout) = layout {
            let ends = [0, u64::from(first), u64::from(first).saturating_add(u64::from(second))];
            prop_assert_eq!(layout.offsets.map(u64::from), ends);
            let placed = layout.placed(block);
            let fits = ends.iter().all(|end| u32::try_from(u64::from(block).saturating_add(*end)).is_ok());
            prop_assert_eq!(placed.is_some(), fits);
            if let Some(placed) = placed {
                prop_assert_eq!(placed.map(u64::from), ends.map(|end| u64::from(block).saturating_add(end)));
            }
        }
    }

    #[test]
    fn an_array_is_as_long_as_its_elements(count in any::<u32>(), each in prop_oneof![0u32..64, any::<u32>()]) {
        let wide = u64::from(count).saturating_mul(u64::from(each));
        prop_assert_eq!(Elements { count, each }.bytes(), u32::try_from(wide).ok());
    }
}
