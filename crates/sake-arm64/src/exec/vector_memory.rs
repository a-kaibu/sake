//! SIMD のレジスタとメモリの間の命令の実行: 番地と値を全て求め、読み、最後に一度だけ書いてから、レジスタを変える。

use super::memory::{load, resolve, store};
use super::vector::build;
use crate::bits::{low32, low64, wide128};
use crate::exec::{Exit, load_data, store_data};
use crate::inst::{Lane, Layout, Shape, VectorMemory};
use crate::simd::{get, put};
use crate::state::{Cpu, Span, Vreg};
use sake_isa::{Addr64, Bus};

/// 一つの命令が触れる最大のバイト数。
const MOST: usize = 64;

/// 命令を実行する (PC は変えない)。
///
/// # 契約
/// - 拒む: 読み書きできなければ `Fault`、番地のレジスタが SP で整列していなければ `Trap`
/// - 後: 命令の状態の変化
/// - 変える: cpu, bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
#[flux_rs::spec(fn(&mut Cpu, &mut B, VectorMemory) -> Result<(), Exit>)]
pub(super) fn execute<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, inst: VectorMemory) -> Result<(), Exit> {
    match inst {
        VectorMemory::Load { size, rt, at } => {
            let at = resolve(cpu, at)?;
            let value = load(bus, at.access, size)?;
            at.write_back(cpu);
            cpu.set_vector(rt, value);
        }
        VectorMemory::Store { size, rt, at } => {
            let at = resolve(cpu, at)?;
            store(bus, at.access, size, cpu.vector(rt))?;
            at.write_back(cpu);
        }
        VectorMemory::LoadPair { size, rt, rt2, at } => {
            let at = resolve(cpu, at)?;
            let bytes = Bytes::load(bus, at.access, low32(size.bytes()).wrapping_mul(2))?;
            at.write_back(cpu);
            cpu.set_vector(rt, bytes.span(0, size));
            cpu.set_vector(rt2, bytes.span(1, size));
        }
        VectorMemory::StorePair { size, rt, rt2, at } => {
            let at = resolve(cpu, at)?;
            let mut bytes = Bytes::new();
            bytes.set_span(0, size, cpu.vector(rt));
            bytes.set_span(1, size, cpu.vector(rt2));
            bytes.store(bus, at.access, low32(size.bytes()).wrapping_mul(2))?;
            at.write_back(cpu);
        }
        VectorMemory::LoadStructure { layout, rt, at } => {
            let at = resolve(cpu, at)?;
            let bytes = Bytes::load(bus, at.access, layout.bytes())?;
            at.write_back(cpu);
            read(cpu, layout, rt, &bytes);
        }
        VectorMemory::StoreStructure { layout, rt, at } => {
            let at = resolve(cpu, at)?;
            let mut bytes = Bytes::new();
            for place in places(layout) {
                bytes.set_element(place.at, place.lane, get(cpu.vector(rt.after(place.register)), place.lane, place.index));
            }
            bytes.store(bus, at.access, layout.bytes())?;
            at.write_back(cpu);
        }
    }
    Ok(())
}

/// 読んだバイトを、構造体の対応に従ってレジスタへ置く。
///
/// # 契約
/// - 後: 全体の形と写す形は、使わない上のビットが 0。一つの要素の形は、他の要素が元のまま
/// - 変える: cpu
#[flux_rs::spec(fn(&mut Cpu, Layout, Vreg, &Bytes))]
fn read(cpu: &mut Cpu, layout: Layout, rt: Vreg, bytes: &Bytes) {
    if let Layout::Whole { groups, members, .. } = layout {
        for register in 0..groups.wrapping_mul(members) {
            cpu.set_vector(rt.after(register), 0);
        }
    }
    if let Layout::Replicate { shape: Shape { lane, count }, members } = layout {
        for register in 0..members {
            let element = bytes.element(register, lane);
            cpu.set_vector(rt.after(register), build(Shape { lane, count }, |_| element));
        }
        return;
    }
    for place in places(layout) {
        let target = rt.after(place.register);
        cpu.set_vector(target, put(cpu.vector(target), place.lane, place.index, bytes.element(place.at, place.lane)));
    }
}

/// メモリの一つの要素と、レジスタの要素の対応。
#[derive(Clone, Copy)]
struct Place {
    /// メモリの始めから数えた要素の番号。
    at: u32,
    /// 最初のレジスタから数えた番号。
    register: u32,
    /// レジスタの中の要素の番号。
    index: u32,
    /// 要素の幅。
    lane: Lane,
}

/// メモリの順に並べた、要素の対応 (写す形では、メモリの要素ごとに一つ目の位置)。
///
/// # 契約
/// - 後: 触れる要素の全て
#[flux_rs::spec(fn(Layout) -> _)]
fn places(layout: Layout) -> impl Iterator<Item = Place> {
    let (lane, first, count, members, total) = match layout {
        Layout::Whole { shape, groups, members } => (shape.lane, 0, shape.count, members, shape.count.wrapping_mul(groups).wrapping_mul(members)),
        Layout::One { lane, index, members } => (lane, index, 1, members, members),
        Layout::Replicate { shape, members } => (shape.lane, 0, 1, members, members),
    };
    (0..total).map(move |at| {
        let (row, member) = (at.checked_div(members).unwrap_or(0), at.checked_rem(members).unwrap_or(0));
        let (group, index) = (row.checked_div(count).unwrap_or(0), row.checked_rem(count).unwrap_or(0));
        Place { at, register: group.wrapping_add(member), index: first.wrapping_add(index), lane }
    })
}

/// 小さい数を、配列の位置として読む。
///
/// # 契約
/// - 前: 256 より小さい @caller
/// - 後: 同じ値
///
/// 篩型で絞らない: 使う側は配列を `get` と反復子で引き、範囲に頼らない
#[flux_rs::spec(fn(u32) -> usize)]
fn small(value: u32) -> usize {
    let [low, ..] = value.to_le_bytes();
    usize::from(low)
}

/// 一つの命令が触れるバイトの並び。
struct Bytes([u8; MOST]);

impl Bytes {
    /// 全て 0。
    ///
    /// # 契約
    /// - 後: 全てのバイトが 0
    #[flux_rs::spec(fn() -> Self)]
    const fn new() -> Bytes {
        Bytes([0; MOST])
    }

    /// 始めの `len` バイトを読む。
    ///
    /// # 契約
    /// - 前: `len` は 64 以下 @caller
    /// - 拒む: 読めなければ `Fault`
    /// - 後: 始めの `len` バイトがメモリの値で、残りは 0
    /// - 変える: bus
    /// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
    ///
    /// 篩型で絞らない: 長さは `get_mut` が確かめ、番地は全ての値
    #[flux_rs::spec(fn(&mut B, Addr64, u32) -> Result<Self, Exit>)]
    fn load<B: Bus<Addr64>>(bus: &mut B, at: Addr64, len: u32) -> Result<Bytes, Exit> {
        let mut bytes = [0; MOST];
        let used = bytes.get_mut(..small(len)).unwrap_or_default();
        load_data(bus, at, used).map_err(Exit::Fault)?;
        Ok(Bytes(bytes))
    }

    /// 始めの `len` バイトを書く。
    ///
    /// # 契約
    /// - 前: `len` は 64 以下 @caller
    /// - 拒む: 書けなければ `Fault`
    /// - 後: メモリが始めの `len` バイトの値
    /// - 変える: bus
    /// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
    ///
    /// 篩型で絞らない: 長さは `get` が確かめ、番地は全ての値
    #[flux_rs::spec(fn(&Self, &mut B, Addr64, u32) -> Result<(), Exit>)]
    fn store<B: Bus<Addr64>>(&self, bus: &mut B, at: Addr64, len: u32) -> Result<(), Exit> {
        let used = self.0.get(..small(len)).unwrap_or_default();
        store_data(bus, at, used).map_err(Exit::Fault)
    }

    /// 始めから数えて `at` 番目の、幅 `lane` の要素の始めのバイトと、バイト数。
    ///
    /// # 契約
    /// - 後: 始めの位置と、幅のバイト数
    ///
    /// 篩型で絞らない: 位置は反復子が範囲を確かめる
    #[flux_rs::spec(fn(u32, Lane) -> (usize, usize))]
    fn place(at: u32, lane: Lane) -> (usize, usize) {
        let size = lane.bits().wrapping_shr(3);
        (small(at.wrapping_mul(size)), small(size))
    }

    /// `at` 番目の、幅 `lane` の要素。
    ///
    /// # 契約
    /// - 後: 小さい順に読んだ値
    ///
    /// 篩型で絞らない: 値はビットの並びで、位置は反復子が範囲を確かめる
    #[flux_rs::spec(fn(&Self, u32, Lane) -> u64)]
    fn element(&self, at: u32, lane: Lane) -> u64 {
        let (first, size) = Self::place(at, lane);
        let mut out = [0; 8];
        for (to, from) in out.iter_mut().zip(self.0.iter().skip(first).take(size)) {
            *to = *from;
        }
        u64::from_le_bytes(out)
    }

    /// `at` 番目の、幅 `lane` の要素を `value` にする。
    ///
    /// # 契約
    /// - 後: その要素が `value` の下位
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値はビットの並びで、位置は反復子が範囲を確かめる
    #[flux_rs::spec(fn(&mut Self, u32, Lane, u64))]
    fn set_element(&mut self, at: u32, lane: Lane, value: u64) {
        let (first, size) = Self::place(at, lane);
        for (to, from) in self.0.iter_mut().skip(first).take(size).zip(value.to_le_bytes()) {
            *to = from;
        }
    }

    /// `at` 番目の、大きさ `size` の値。
    ///
    /// # 契約
    /// - 後: 小さい順に読んだ値
    ///
    /// 篩型で絞らない: 値はビットの並びで、位置は反復子が範囲を確かめる
    #[flux_rs::spec(fn(&Self, u32, Span) -> u128)]
    fn span(&self, at: u32, size: Span) -> u128 {
        let lane = match size {
            Span::B1 => Lane::B,
            Span::B2 => Lane::H,
            Span::B4 => Lane::S,
            Span::B8 => Lane::D,
            Span::B16 => {
                let first = at.wrapping_mul(2);
                let high = wide128(self.element(first.wrapping_add(1), Lane::D));
                return wide128(self.element(first, Lane::D)) | high.wrapping_shl(64);
            }
        };
        wide128(self.element(at, lane))
    }

    /// `at` 番目の、大きさ `size` の値を `value` にする。
    ///
    /// # 契約
    /// - 後: その値が `value` の下位
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値はビットの並びで、位置は反復子が範囲を確かめる
    #[flux_rs::spec(fn(&mut Self, u32, Span, u128))]
    fn set_span(&mut self, at: u32, size: Span, value: u128) {
        let lane = match size {
            Span::B1 => Lane::B,
            Span::B2 => Lane::H,
            Span::B4 => Lane::S,
            Span::B8 => Lane::D,
            Span::B16 => {
                let first = at.wrapping_mul(2);
                self.set_element(first, Lane::D, low64(value));
                self.set_element(first.wrapping_add(1), Lane::D, low64(value.wrapping_shr(64)));
                return;
            }
        };
        self.set_element(at, lane, low64(value));
    }
}
