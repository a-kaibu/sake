//! 型ごとのデータの形。どの位置が文字列の番地で、どれだけが意味を持ち、比較がどう見るか。
//!
//! 全て Windows 実機 (docs/measured/dnsapi.md) で測った。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::word::Word;

/// 文字列の番地の欄の比べ方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// 名前 (大文字と小文字、終わりの `.` 一つを区別しない)。
    Name,
    /// 大文字と小文字を区別しない文字列。
    Fold,
    /// そのままの文字列。
    Exact,
}

/// データの欄の一つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// 位置 `at` からの `length` バイト。
    Bytes {
        /// データの中の位置。
        at: usize,
        /// バイト数。
        length: usize,
    },
    /// 位置 `at` の文字列の番地。`required` なら NULL の複写は失敗する。
    Text {
        /// データの中の位置。
        at: usize,
        /// 比べ方。
        rule: Rule,
        /// NULL を写せない。
        required: bool,
    },
    /// 位置 `at` の、`length` バイトを指す番地 (複写だけが使う)。
    Buffer {
        /// データの中の位置。
        at: usize,
        /// 指す先のバイト数。
        length: usize,
    },
}

/// 比較の見方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparing {
    /// wDataLength とそのバイトがすべて同じ (番地は値のまま)。
    Raw,
    /// [`Slot`] の欄だけ。wDataLength は見ない。
    Slots,
}

/// データの形。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shape {
    /// 欄。番地の欄は位置の順。
    pub slots: Vec<Slot>,
    /// 複写の wDataLength。
    pub length: u16,
    /// 比較の見方。
    pub comparing: Comparing,
    /// 番地の欄を持つ型 (複写の旗 0x1000)。
    pub pointers: bool,
    /// 番地の欄の幅。
    pub width: Word,
}

/// レコードの型と wDataLength。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Typed {
    /// 型。
    pub kind: u16,
    /// wDataLength。
    pub length: u16,
    /// レコードを読むプログラムの番地の幅 (データの番地の欄の大きさ)。
    pub width: Word,
}

/// TXT の文字列の数の上限。
pub const MOST_STRINGS: usize = 0x1000;

/// 形を決めるために読むデータの先頭のバイト数。
///
/// # 契約
/// - 後: [`shape`] が `head` から読む位置はこの数より小さい @test(shapes_read_only_the_head)
#[must_use]
pub const fn head_length(kind: u16, width: Word) -> usize {
    match kind {
        13 | 16 | 19 | 20 | 49 => 4,
        24 | 46 => 20,
        25 | 43 | 48 | 52 => 6,
        47 => match width {
            Word::Narrow => 6,
            Word::Wide => 10,
        },
        41 => 2,
        50 => 8,
        51 => 5,
        249 | 250 => match width {
            Word::Narrow => 36,
            Word::Wide => 52,
        },
        _ => 0,
    }
}

/// `head` の位置 `at` の 16 ビット (無ければ 0)。
fn half(head: &[u8], at: usize) -> usize {
    let low = head.get(at).copied().absent(Absent::PastEnd, 0);
    let high = head.get(at.saturating_add(1)).copied().absent(Absent::PastEnd, 0);
    usize::from(u16::from_le_bytes([low, high]))
}

/// `head` の位置 `at` の 1 バイト (無ければ 0)。
fn byte(head: &[u8], at: usize) -> usize {
    usize::from(head.get(at).copied().absent(Absent::PastEnd, 0))
}

const fn bytes(at: usize, length: usize) -> Slot {
    Slot::Bytes { at, length }
}

const fn name(at: usize) -> Slot {
    Slot::Text { at, rule: Rule::Name, required: true }
}

fn made(slots: Vec<Slot>, length: usize, comparing: Comparing) -> Shape {
    let pointers = slots.iter().any(|slot| !matches!(slot, Slot::Bytes { .. }));
    Shape { slots, length: sake_num::Clamped::clamped(length), comparing, pointers, width: Word::Narrow }
}

fn fields(slots: Vec<Slot>, length: usize) -> Shape {
    made(slots, length, Comparing::Slots)
}

/// 型と wDataLength が `typed`、データの先頭が `head` のレコードの形。TXT の数が多すぎれば `None`。
///
/// # 契約
/// - 拒む: [`MOST_STRINGS`] を超える TXT は `None`
/// - 後: 型ごとの欄と複写の長さ @test(shapes_read_only_the_head) @test(sake::guests dnsrecords::the_default_host_matches_windows)
#[must_use]
pub fn shape(Typed { kind, length, width }: Typed, head: &[u8]) -> Option<Shape> {
    let source = usize::from(length);
    let layout = Layout::of(width);
    let pointer = layout.pointer;
    let shaped = match kind {
        1 => fields(vec![bytes(0, 4)], if source == 0 { 0 } else { 4 }),
        2..=5 | 7..=9 | 12 => fields(vec![name(0)], pointer),
        39 => made(vec![name(0)], pointer, Comparing::Raw),
        14 | 17 => fields(vec![name(0), name(pointer)], layout.pointers(2)),
        15 | 18 | 21 => fields(vec![name(0), bytes(pointer, 2)], layout.aligned(pointer.saturating_add(4))),
        33 => fields(vec![name(0), bytes(pointer, 6)], layout.aligned(pointer.saturating_add(8))),
        6 => fields(vec![name(0), name(pointer), bytes(layout.pointers(2), 20)], layout.aligned(layout.pointers(2).saturating_add(20))),
        13 | 16 | 19 | 20 => {
            let count = half(head, 0).saturating_add(half(head, 2).saturating_mul(0x1_0000));
            if count > MOST_STRINGS {
                return None;
            }
            // 数の後の番地の並びは番地の幅に揃う
            let first = layout.aligned(4);
            let texts = (0..count).map(|index| Slot::Text { at: first.saturating_add(layout.pointers(index)), rule: Rule::Exact, required: true });
            let slots = std::iter::once(bytes(0, 4)).chain(texts).collect();
            let mut shaped = fields(slots, layout.pointers(count).saturating_add(first).saturating_add(pointer));
            shaped.pointers = true;
            shaped
        }
        24 | 46 => {
            let signature = half(head, 18);
            let signer = layout.aligned(20);
            let after = signer.saturating_add(pointer);
            fields(vec![bytes(0, 20), name(signer), bytes(after, signature)], signature.saturating_add(layout.aligned(after.saturating_add(1))))
        }
        47 => {
            let bitmap = half(head, pointer);
            let after = pointer.saturating_add(4);
            fields(vec![name(0), bytes(pointer, 2), bytes(after, bitmap)], bitmap.saturating_add(layout.aligned(after.saturating_add(1))))
        }
        35 => {
            let text = |at, rule| Slot::Text { at, rule, required: true };
            let first = layout.aligned(4);
            let at = |index| first.saturating_add(layout.pointers(index));
            fields(vec![bytes(0, 4), text(at(0), Rule::Fold), text(at(1), Rule::Exact), text(at(2), Rule::Exact), name(at(3))], at(4))
        }
        25 | 43 | 48 => {
            let key = half(head, 4);
            fields(vec![bytes(0, 6), bytes(8, key)], key.saturating_add(10))
        }
        41 => {
            let option = half(head, 0);
            fields(vec![bytes(0, 2), bytes(4, option)], option.saturating_add(6))
        }
        49 => {
            let digest = half(head, 0);
            fields(vec![bytes(0, digest.saturating_add(4))], digest.saturating_add(8))
        }
        50 => {
            let rest = byte(head, 4).saturating_add(byte(head, 5)).saturating_add(half(head, 6));
            fields(vec![bytes(0, rest.saturating_add(8))], rest.saturating_add(10))
        }
        51 => {
            let salt = byte(head, 4);
            fields(vec![bytes(0, 5), bytes(8, salt)], salt.saturating_add(10))
        }
        52 => {
            let certificate = half(head, 4);
            fields(vec![bytes(0, 3), bytes(4, 2), bytes(9, certificate)], certificate.saturating_add(9).max(10))
        }
        // 四つの番地の欄の後の数の欄の場所は、番地の欄の大きさだけ後ろ
        249 => keyed(layout, source, [byte(head, layout.pointers(4).saturating_add(16)), half(head, layout.pointers(4).saturating_add(12)), half(head, layout.pointers(4).saturating_add(14))]),
        250 => keyed(layout, source, [byte(head, layout.pointers(4).saturating_add(18)), half(head, layout.pointers(4).saturating_add(14)), half(head, layout.pointers(4).saturating_add(16))]),
        0xFF02 => {
            let server = layout.aligned(12);
            made(vec![bytes(0, 12), name(server)], server.saturating_add(pointer), Comparing::Raw)
        }
        _ => made(vec![bytes(0, source)], source, Comparing::Raw),
    };
    Some(Shape { width, ..shaped })
}

/// 番地の幅ごとの、番地の欄の並びと揃え。
#[derive(Debug, Clone, Copy)]
struct Layout {
    pointer: usize,
}

impl Layout {
    fn of(width: Word) -> Self {
        Self { pointer: sake_num::host_len(width.size()) }
    }

    /// 番地の欄 `count` 個の大きさ。
    const fn pointers(self, count: usize) -> usize {
        self.pointer.saturating_mul(count)
    }

    /// `at` 以上で番地の幅に揃う最初の位置。
    fn aligned(self, at: usize) -> usize {
        at.next_multiple_of(self.pointer.max(1))
    }
}

/// TKEY と TSIG。算法の名前と三つの指す先 (算法の電文、鍵か署名、他のデータ) の後に、20 バイトの数の欄。
fn keyed(layout: Layout, source: usize, [packet, key, other]: [usize; 3]) -> Shape {
    let buffer = |at, length| Slot::Buffer { at, length };
    let owner = Slot::Text { at: 0, rule: Rule::Name, required: false };
    // x64 の複写の wDataLength は構造体の大きさ (番地 4 つと 24 バイト)
    let source = if layout.pointer == 8 { layout.pointers(4).saturating_add(24) } else { source };
    made(vec![owner, buffer(layout.pointers(1), packet), buffer(layout.pointers(2), key), buffer(layout.pointers(3), other), bytes(layout.pointers(4), 20)], source, Comparing::Raw)
}

impl Shape {
    /// 元のデータから読むバイト数 (欄の終わりの最大)。
    ///
    /// # 契約
    /// - 後: どの欄の終わりもこの数以下 @test(shapes_read_only_the_head)
    #[must_use]
    pub fn used(&self) -> usize {
        let pointer = Layout::of(self.width).pointer;
        let mut used = 0;
        for slot in &self.slots {
            used = used.max(match *slot {
                Slot::Bytes { at, length } => at.saturating_add(length),
                Slot::Text { at, .. } | Slot::Buffer { at, .. } => at.saturating_add(pointer),
            });
        }
        used
    }
}
