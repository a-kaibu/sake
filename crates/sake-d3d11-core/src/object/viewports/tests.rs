use proptest::collection::vec;
use proptest::prelude::{prop_assert, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{rs_get_scissor_rects, rs_get_viewports, rs_get_viewports10, rs_set_scissor_rects, rs_set_viewports, rs_set_viewports10};
use crate::object::Kind;
use crate::object::context::Contexts;
use crate::object::testing::{OUT, ROOM, contexts, memory};
use crate::lives::Objects;
use crate::raster::{from_ten, to_ten};

/// 数を渡す語。
const MANY: u32 = 0x4000;

type Set = fn(Contexts<'_>, (ComObject, DataLength, Va)) -> Result<Answer, Halt>;
type Get = fn(Contexts<'_>, (ComObject, Va, Va)) -> Result<Answer, Halt>;

/// `rows` をゲストに置いて決め、`asked` 個を尋ねて、数と書かれた語を返す。
fn round<const N: usize>(set: Set, get: Get, rows: &[[u32; N]], asked: u32) -> Result<(u32, Vec<u32>), Halt> {
    let (mut objects, ..): (Objects<Kind>, _, _) = contexts(Some(0));
    let mut discarded = None;
    let mut memory: BTreeMap<u32, u8> = memory(0);
    for (at, byte) in (OUT..).zip(rows.iter().flatten().flat_map(|word| word.to_le_bytes())) {
        memory.insert(at, byte);
    }
    for (at, byte) in (MANY..).zip(asked.to_le_bytes()) {
        memory.insert(at, byte);
    }
    let count = DataLength(u32::try_from(rows.len()).expect("数"));
    set(Contexts { objects: &mut objects, discarded: &mut discarded, guest: Guest::sole(&mut memory) }, (ComObject(ROOM), count, Va::new(OUT)))?;
    for (at, byte) in (0..400).map(|at| OUT.checked_add(at).expect("番地")).zip(core::iter::repeat(0xAA)) {
        memory.insert(at, byte);
    }
    get(Contexts { objects: &mut objects, discarded: &mut discarded, guest: Guest::sole(&mut memory) }, (ComObject(ROOM), Va::new(MANY), Va::new(OUT)))?;
    let many: Vec<u8> = memory.range(MANY..).map(|(_, byte)| *byte).collect();
    let many = u32::from_le_bytes(many.try_into().expect("4 バイト"));
    let bytes: Vec<u8> = memory.range(OUT..MANY).map(|(_, byte)| *byte).take(usize::try_from(asked).expect("数").saturating_mul(size_of::<[u32; N]>())).collect();
    Ok((many, bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect()))
}

/// `rows` を `asked` 行だけ (足りない行は 0) 並べた語。
fn listed<const N: usize>(rows: &[[u32; N]], asked: u32) -> Vec<u32> {
    rows.iter().copied().chain(core::iter::repeat([0; N])).take(usize::try_from(asked).expect("数")).flatten().collect()
}

proptest! {
    /// 正しい範囲は決めた並びで返り、数は少ない方になる。D3D10 の整数の形は float を通して元に戻る。
    #[test]
    fn viewports_read_back(sizes in vec((0u32..512, 0u32..512, 1u32..512, 1u32..512), 0..4), asked in 1u32..6) {
        let ten: Vec<[u32; 6]> = sizes.iter().map(|&(x, y, width, height)| [x, y, width, height, 0, 0x3F80_0000]).collect();
        let floats: Vec<[u32; 6]> = ten.iter().copied().map(from_ten).collect();
        let count = u32::try_from(floats.len()).expect("数").min(asked);
        prop_assert_eq!(round(rs_set_viewports, rs_get_viewports, &floats, asked), Ok((count, listed(&floats, asked))));
        let back: Vec<[u32; 6]> = floats.iter().copied().map(to_ten).collect();
        prop_assert_eq!(round(rs_set_viewports10, rs_get_viewports10, &ten, asked), Ok((count, listed(&back, asked))));
    }

    /// 切り抜きの矩形は、逆さのものが一つでもあれば何も変えない。
    #[test]
    fn a_backwards_scissor_changes_nothing(left in 1u32..100, asked in 1u32..4) {
        let good = [0, 0, left, left];
        let bad = [left, 0, 0, left];
        prop_assert_eq!(round(rs_set_scissor_rects, rs_get_scissor_rects, &[good], asked), Ok((1, listed(&[good], asked))));
        prop_assert_eq!(round(rs_set_scissor_rects, rs_get_scissor_rects, &[good, bad], asked), Ok((0, listed::<4>(&[], asked))));
    }

    /// 16 より多い範囲は扱わない。
    #[test]
    fn more_than_sixteen_are_refused(count in 17u32..40) {
        let rows = vec![[0u32; 4]; usize::try_from(count).expect("数")];
        prop_assert!(round(rs_set_scissor_rects, rs_get_scissor_rects, &rows, 1).is_err());
    }
}
