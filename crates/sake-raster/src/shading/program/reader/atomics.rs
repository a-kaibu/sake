//! 他の糸が間に入らない読み書きの命令を読む。

use super::*;

impl Reader {
    /// atomic の命令 `opcode`。
    ///
    /// # 契約
    /// - 拒む: 書ける口か分け持つ記憶でないか、読めない引数なら `None`
    /// - 後: 並べ方ごとの番地の形にした命令 @test(sake::guests d3d11atomic::the_default_host_matches_windows)
    /// - 失敗: 変えうる words — 途中まで読む
    pub(super) fn atomic(&self, opcode: u32, saturate: bool, words: &mut Tokens<'_>) -> Option<Step> {
        let (op, returns) = Atomic::of(opcode)?;
        let to = if returns { Some(write(words, saturate)?) } else { None };
        let operand = Operand::read(words)?;
        // 番地の引数は、構造の並びは番号と中の位置、生の並びはバイトの位置、型のある並びは要素の番号。
        let at = integer(words)?;
        let source = self.declared(&operand, |_| true).filter(|source| source.space != Space::Read)?;
        let address = match self.layout(&source)? {
            Layout::Structured(_) => [component(at, 0), component(at, 1)],
            Layout::Raw => [ZERO, component(at, 0)],
            Layout::Typed(_) => [component(at, 0), ZERO],
        };
        let compare = if op.compares() { Some(integer(words)?) } else { None };
        Some(Step::Atomic(op, to, source, address, compare, integer(words)?))
    }

    /// 口か分け持つ記憶 `source` の並べ方。
    ///
    /// # 契約
    /// - 拒む: 宣言が無ければ `None`
    /// - 後: 宣言の並べ方 @test(sake::guests d3d11atomic::the_default_host_matches_windows)
    fn layout(&self, source: &Source) -> Option<Layout> {
        match source.space {
            Space::Shared => self.code.shared.iter().find(|shared| shared.slot == source.slot).map(|shared| shared.layout),
            Space::Read | Space::Written => self.code.bindings().into_iter().find(|binding| binding.slot == source.slot && binding.written).map(|binding| binding.layout),
        }
    }
}

/// 引数 `read` の要素 `part` を四つの要素に持つ引数。
///
/// # 契約
/// - 後: どの要素も `read` の要素 `part` @test(a_component_is_repeated)
fn component(read: Read, part: usize) -> Read {
    let value = match read.value {
        Value::Literal(parts) => Value::Literal([parts.get(part).copied().absent(Absent::PastEnd, 0); PARTS]),
        Value::Register { place, moved, parts } => Value::Register { place, moved, parts: [parts.get(part).copied().absent(Absent::PastEnd, 0); PARTS] },
    };
    Read { value, ..read }
}

#[cfg(test)]
mod tests {
    use super::{Read, Value, component};

    #[test]
    fn a_component_is_repeated() {
        let read = Read { value: Value::Literal([1, 2, 3, 4]), absolute: false, negative: true };
        assert_eq!(component(read, 1), Read { value: Value::Literal([2; 4]), ..read });
    }
}
