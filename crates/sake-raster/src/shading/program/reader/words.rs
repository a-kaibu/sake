//! 引数の種類ごとの読み方と、命令の番号と演算の対応。

use super::*;

/// 次の読む引数。
///
/// # 契約
/// - 拒む: 読める値でなければ `None`
/// - 後: 値と、符号と絶対値の印 @test(the_used_shaders_are_read)
/// - 失敗: 変えうる words — 途中まで読む
pub(super) fn read(words: &mut Tokens<'_>) -> Option<Read> {
    let operand = Operand::read(words)?;
    let value = if bits(operand.token, 12, 8) == LITERAL {
        Value::Literal(operand.literal)
    } else {
        Value::Register { place: operand.place()?, moved: operand.moved, parts: operand.parts()? }
    };
    let (negative, absolute) = match operand.change {
        0 => (false, false),
        1 => (true, false),
        2 => (false, true),
        3 => (true, true),
        _ => return None,
    };
    Some(Read { value, absolute, negative })
}

/// 次の、整数として読む引数。
///
/// # 契約
/// - 拒む: 読めないか、絶対値の印 (整数の命令には無い) があるなら `None`
/// - 後: 値と、2 の補数にする印 @test(the_used_shaders_are_read)
/// - 失敗: 変えうる words — 途中まで読む
pub(super) fn integer(words: &mut Tokens<'_>) -> Option<Read> {
    read(words).filter(|read| !read.absolute)
}

/// 次の二つの書く引数 (整数の積と商の命令)。
///
/// # 契約
/// - 拒む: 書けないか、収める印があるか、番号にレジスタを足すなら `None`
/// - 後: 二つの書く先 @test(the_used_shaders_are_read)
/// - 失敗: 変えうる words — 途中まで読む
pub(super) fn paired(words: &mut Tokens<'_>, saturate: bool) -> Option<(Write, Write)> {
    let (first, second) = (write(words, false)?, write(words, false)?);
    (!saturate && first.moved.is_none() && second.moved.is_none()).then_some((first, second))
}

/// 次の書く引数。
///
/// # 契約
/// - 拒む: 書ける場所でなければ `None`
/// - 後: 場所と覆い @test(the_used_shaders_are_read)
/// - 失敗: 変えうる words — 途中まで読む
pub(super) fn write(words: &mut Tokens<'_>, saturate: bool) -> Option<Write> {
    let operand = Operand::read(words)?;
    let place = match (bits(operand.token, 12, 8), operand.place()) {
        (13, _) => None,
        (_, Some(place @ (Place::Temp(_) | Place::Output(_) | Place::Array(..) | Place::Depth))) => Some(place),
        _ => return None,
    };
    let mask = match operand.token & 0xF {
        0x2 => [4, 5, 6, 7].map(|at| bits(operand.token, at, 1) == 1),
        // 要素が一つの場所 (深さ) か、捨てる先。
        0x0 | 0x1 => [true, false, false, false],
        _ => return None,
    };
    Some(Write { place, moved: operand.moved, mask, saturate })
}

/// 引数一つの命令の番号。
///
/// # 契約
/// - 拒む: 他の命令なら `None`
/// - 後: 番号の命令 @test(the_used_shaders_are_read)
pub(super) const fn unary(opcode: u32) -> Option<Unary> {
    Some(match opcode {
        // `deriv_rtx` と `deriv_rtx_coarse` (縦も同じ)。実機の値は組で一つ。
        11 | 122 => Unary::SlopeAcross,
        12 | 124 => Unary::SlopeDown,
        129 => Unary::Reciprocal,
        130 => Unary::ToHalf,
        131 => Unary::FromHalf,
        134 => Unary::CountBits,
        135 => Unary::FirstHigh,
        136 => Unary::FirstLow,
        137 => Unary::FirstHighSigned,
        141 => Unary::ReverseBits,
        123 => Unary::SlopeAcrossFine,
        125 => Unary::SlopeDownFine,
        25 => Unary::Exp,
        26 => Unary::Fraction,
        27 => Unary::ToInt,
        28 => Unary::ToUint,
        40 => Unary::Negate,
        43 => Unary::FromInt,
        47 => Unary::Log,
        54 => Unary::Move,
        59 => Unary::Not,
        64 => Unary::Nearest,
        65 => Unary::Floor,
        66 => Unary::Ceil,
        67 => Unary::Trunc,
        68 => Unary::InverseRoot,
        75 => Unary::Root,
        86 => Unary::FromUint,
        _ => return None,
    })
}

/// 引数二つの命令の番号。
///
/// # 契約
/// - 拒む: 他の命令なら `None`
/// - 後: 番号の命令 @test(the_used_shaders_are_read)
pub(super) const fn binary(opcode: u32) -> Option<Binary> {
    Some(match opcode {
        0 => Binary::Add,
        1 => Binary::And,
        14 => Binary::Div,
        24 => Binary::Equal,
        29 => Binary::AtLeast,
        30 => Binary::AddInt,
        32 => Binary::EqualInt,
        33 => Binary::AtLeastInt,
        34 => Binary::LessInt,
        36 => Binary::MaxInt,
        37 => Binary::MinInt,
        39 => Binary::UnequalInt,
        41 => Binary::Left,
        42 => Binary::Right,
        49 => Binary::Less,
        51 => Binary::Min,
        52 => Binary::Max,
        56 => Binary::Mul,
        57 => Binary::Unequal,
        60 => Binary::Or,
        79 => Binary::LessUint,
        83 => Binary::MaxUint,
        84 => Binary::MinUint,
        80 => Binary::AtLeastUint,
        85 => Binary::RightUint,
        87 => Binary::Xor,
        _ => return None,
    })
}

/// レジスタ `at` の、覆い `mask` の要素を `into` に足す。
///
/// # 契約
/// - 後: 覆いの要素を番号の順に足した @test(the_used_shaders_are_read)
pub(super) fn masked(into: &mut Vec<(usize, usize)>, at: usize, mask: usize) {
    for (part, bit) in (0..PARTS).zip([1, 2, 4, 8]) {
        if mask & bit != 0 {
            into.push((at, part));
        }
    }
}

/// 一つの組が分け持つ記憶のバイト数の上限 (Shader Model 5 の 32 KiB)。
const MOST_SHARED: u32 = 32_768;

impl Recipe {
    /// 宣言 `declared` を書く。
    ///
    /// # 契約
    /// - 拒む: 口の番号が 32 ビットを超えるか、番号で引く並びが番号の順でなければ `None`
    /// - 後: 宣言をシェーダーに書いた @test(the_used_shaders_are_read)
    pub(super) fn declare(&mut self, declared: Declared) -> Option<()> {
        match declared {
            Declared::View(slot, form) => {
                let slot = u32::try_from(slot).ok()?;
                self.views.push(slot);
                self.forms.push((slot, form));
            }
            Declared::Buffer(slot, count) => self.buffers.push((u32::try_from(slot).ok()?, u32::try_from(count).ok()?)),
            Declared::Picker(slot) => self.pickers.push(u32::try_from(slot).ok()?),
            Declared::Flags => {}
            Declared::Fed(at) => self.inputs = self.inputs.max(at.saturating_add(1)),
            Declared::Passed(at, mask) => {
                masked(&mut self.reads, at, mask);
                self.inputs = self.inputs.max(at.saturating_add(1));
            }
            Declared::Held(at, mask) => {
                masked(&mut self.holds, at, mask);
                self.inputs = self.inputs.max(at.saturating_add(1));
            }
            Declared::Made(at, system) => {
                self.systems.push((at, system));
                self.inputs = self.inputs.max(at.saturating_add(1));
            }
            Declared::Output(at) => {
                self.outputs = self.outputs.max(at.saturating_add(1));
                self.declared |= u32::try_from(at).ok().and_then(|at| 1u32.checked_shl(at))?;
            }
            Declared::Position(at) => {
                self.position = Some(at);
                self.outputs = self.outputs.max(at.saturating_add(1));
            }
            Declared::Depth => self.depth = true,
            Declared::Group(sizes) => self.group = sizes,
            Declared::Store(slot) => self.stores.push(u32::try_from(slot).ok()?),
            Declared::Shared(slot, layout, bytes) => {
                if bytes > MOST_SHARED {
                    return None;
                }
                self.shared.push(Shared { slot: u32::try_from(slot).ok()?, layout, bytes });
            }
            Declared::Bound(written, slot, layout) => {
                let slot = u32::try_from(slot).ok()?;
                if written {
                    self.stores.push(slot);
                }
                self.bindings.push(Binding { written, slot, layout });
            }
            Declared::Temps(count) => self.temps = count,
            Declared::Array(at, len) => {
                if at != self.arrays.len() {
                    return None;
                }
                self.arrays.push(len);
            }
        }
        Some(())
    }
}
