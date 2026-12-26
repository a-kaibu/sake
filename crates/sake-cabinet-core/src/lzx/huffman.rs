//! LZX の正準ハフマン符号と、符号の長さの読み方。

use super::bits::Bits;

/// 符号の長さの上限。
const LONGEST: usize = 16;
/// 長さを表す木の記号の数。
const PRETREE: usize = 20;

/// 正準ハフマン符号。
#[derive(Debug)]
pub(super) struct Code {
    /// 長さごとの符号の数。
    counts: [u16; LONGEST + 1],
    /// 符号の順に並べた記号。
    symbols: Vec<u16>,
}

impl Code {
    /// 記号ごとの符号の長さ `lengths` (0 は使わない) の符号。符号が足りなくなる長さの組は `None`。
    pub(super) fn new(lengths: &[u8]) -> Option<Self> {
        let mut counts = [0_u16; LONGEST + 1];
        for &length in lengths {
            let count = counts.get_mut(usize::from(length))?;
            *count = count.checked_add(1)?;
        }
        let mut left = 1_i32;
        for &count in counts.iter().skip(1) {
            left = left.checked_mul(2)?.checked_sub(i32::from(count))?;
            if left < 0 {
                return None;
            }
        }
        let mut symbols = Vec::with_capacity(lengths.len());
        for wanted in 1..=LONGEST {
            for (symbol, &length) in lengths.iter().enumerate() {
                if usize::from(length) == wanted {
                    symbols.push(u16::try_from(symbol).ok()?);
                }
            }
        }
        Some(Self { counts, symbols })
    }

    /// 次の記号。どの符号でもなければ `None`。
    pub(super) fn decode(&self, bits: &mut Bits<'_>) -> Option<u16> {
        let (mut code, mut first, mut index) = (0_u32, 0_u32, 0_u32);
        for &count in self.counts.iter().skip(1) {
            code |= bits.take(1)?;
            let count = u32::from(count);
            if let Some(within) = code.checked_sub(first).filter(|&within| within < count) {
                return self.symbols.get(usize::try_from(index.checked_add(within)?).ok()?).copied();
            }
            index = index.checked_add(count)?;
            first = first.checked_add(count)?.checked_mul(2)?;
            code = code.checked_mul(2)?;
        }
        None
    }
}

/// 前の長さから `delta` を引いた長さ (17 で割った余り)。
fn less(previous: u8, delta: u16) -> Option<u8> {
    u8::try_from(u16::from(previous).checked_add(17)?.checked_sub(delta)? % 17).ok()
}

/// `lengths` の符号の長さを、前の長さとの差として読む。初めに長さを表す木 (4 ビット × 20) がある。
pub(super) fn read_lengths(bits: &mut Bits<'_>, lengths: &mut [u8]) -> Option<()> {
    let mut pretree = [0; PRETREE];
    for length in &mut pretree {
        *length = u8::try_from(bits.take(4)?).ok()?;
    }
    let pretree = Code::new(&pretree)?;
    let mut rest = lengths;
    while !rest.is_empty() {
        let symbol = pretree.decode(bits)?;
        let (run, value) = match symbol {
            0..=16 => (1, less(*rest.first()?, symbol)?),
            17 => (bits.take(4)?.checked_add(4)?, 0),
            18 => (bits.take(5)?.checked_add(20)?, 0),
            19 => {
                let run = bits.take(1)?.checked_add(4)?;
                let symbol = pretree.decode(bits).filter(|&symbol| symbol <= 16)?;
                (run, less(*rest.first()?, symbol)?)
            }
            _ => return None,
        };
        let (filled, after) = rest.split_at_mut_checked(usize::try_from(run).ok()?)?;
        filled.fill(value);
        rest = after;
    }
    Some(())
}
