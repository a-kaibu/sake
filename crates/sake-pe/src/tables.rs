//! 移し替えと取り込みとスレッドの表の読み方。

use super::*;

/// TLS のディレクトリ (`rva` から `len` バイト)。指すアドレス (望む基底 `base` での仮想アドレス) は
/// イメージの中になければならない。内容はスレッドごとにページの境から置くので、ページまでの
/// アラインメント (Characteristics の値 13 まで) を満たす。
pub(super) fn tls<A: Width>(contents: &[u8], base: A, rva: u32, len: u32) -> Result<Tls<A>, PeError> {
    let bad = PeError::Malformed(Defect::Tls);
    // 4 つの番地の後に、0 の埋め草の大きさと Characteristics が 4 バイトずつ続く。
    let after = A::BYTES.checked_mul(4).ok_or(bad)?;
    let align_at = after.checked_add(4).ok_or(bad)?;
    if len < align_at.checked_add(4).ok_or(bad)? {
        return Err(bad);
    }
    let field = |offset: u32| rva.checked_add(offset).and_then(|at| rva_u32(contents, at)).ok_or(bad);
    let address = |index: u32| index.checked_mul(A::BYTES).and_then(|offset| rva.checked_add(offset)).and_then(|at| A::read(contents, host_len(at))).ok_or(bad);
    let (start, end, index, callbacks, zero_fill) = (address(0)?, address(1)?, address(2)?, address(3)?, field(after)?);
    // Characteristics の 20〜23 ビット: 0 なら既定、n なら 2^(n-1) バイト。
    let align = (field(align_at)? >> 20) & 0xF;
    if align > 13 {
        return Err(PeError::Unsupported(Feature::TlsAlignment(1u32.unbounded_shl(align.saturating_sub(1)))));
    }
    let size = len64(contents.len());
    let inside = |va: A, len: u64| va.wide().checked_sub(base.wide()).and_then(|at| at.checked_add(len)).is_some_and(|end| end <= size);
    let template = end.wide().checked_sub(start.wide()).ok_or(bad)?;
    if !(inside(start, template) && inside(index, 4) && (callbacks.wide() == 0 || inside(callbacks, u64::from(A::BYTES)))) {
        return Err(bad);
    }
    Ok(Tls { start, end, index, callbacks, zero_fill })
}

/// 再配置の場所 (RVA) の、直す大きさごとの並び。
#[derive(Default)]
pub(super) struct Relocations {
    /// 番地の幅の場所。
    pub(super) address: Vec<u32>,
    /// 下の 32 ビットだけの場所。
    pub(super) low: Vec<u32>,
}

/// 再配置の場所 (RVA) の並び。
pub(super) fn relocations<A: Width>(contents: &[u8], rva: u32, len: u32) -> Result<Relocations, PeError> {
    let bad = PeError::Malformed(Defect::Relocation);
    let end = rva.checked_add(len).ok_or(bad)?;
    if host_len(end) > contents.len() {
        return Err(PeError::Malformed(Defect::Directory));
    }
    // 項目は 2 バイトなので、場所の数は表の長さの半分を超えない (表はイメージの中に収まる)。
    let mut places = Relocations { address: Vec::with_capacity(host_len(len / 2)), low: Vec::new() };
    let mut at = rva;
    // 8 バイトに満たない残りは、表の終わりの詰め物である。
    while end.saturating_sub(at) >= 8 {
        let page = rva_u32(contents, at).ok_or(bad)?;
        let block = rva_u32(contents, at.checked_add(4).ok_or(bad)?).ok_or(bad)?;
        let next = at.checked_add(block).ok_or(bad)?;
        if block < 8 || block % 2 != 0 || next > end {
            return Err(bad);
        }
        let mut entry = at.checked_add(8).ok_or(bad)?;
        while entry < next {
            let value = u16_at(contents, host_len(entry)).ok_or(bad)?;
            let kind = u8::try_from(value >> 12).map_err(|_| bad)?;
            // 0 は詰め物。
            if kind != 0 {
                let place = page.checked_add(u32::from(value & 0xFFF)).ok_or(bad)?;
                match A::place(kind).ok_or(PeError::Unsupported(Feature::RelocationType(kind)))? {
                    Place::Address => {
                        A::read(contents, host_len(place)).ok_or(bad)?;
                        places.address.push(place);
                    }
                    Place::Low => {
                        rva_u32(contents, place).ok_or(bad)?;
                        places.low.push(place);
                    }
                }
            }
            entry = entry.checked_add(2).ok_or(bad)?;
        }
        at = next;
    }
    Ok(places)
}

/// 記述子の順、表の順の import (モジュール、名前か序数、アドレスの表の場所)。
pub(super) fn imports<A: Width>(contents: &[u8], rva: u32) -> Result<Vec<Import>, PeError> {
    let bad = PeError::Malformed(Defect::Import);
    let field = |at: u32, offset: u32| at.checked_add(offset).and_then(|at| rva_u32(contents, at)).ok_or(bad);
    let address = |at: u32, offset: u32| at.checked_add(offset).and_then(|at| A::read(contents, host_len(at))).map(A::wide).ok_or(bad);
    // 番地の最も上のビットが、序数の印。
    let ordinal = 1u64.rotate_right(1) >> 64u32.saturating_sub(A::BYTES.saturating_mul(8));
    let mut found = Vec::new();
    let mut descriptor = rva;
    loop {
        let (lookup, name, first) = (field(descriptor, 0)?, field(descriptor, 12)?, field(descriptor, 16)?);
        if name == 0 && first == 0 {
            return Ok(found);
        }
        if name == 0 || first == 0 {
            return Err(bad);
        }
        let module: Rc<str> = Rc::from(name_str_at(contents, name)?);
        // 名前の表が無ければ、アドレスの表が名前を兼ねる。
        let lookup = if lookup == 0 { first } else { lookup };
        let mut index = 0u32;
        loop {
            let offset = index.checked_mul(A::BYTES).ok_or(bad)?;
            let thunk = address(lookup, offset)?;
            if thunk == 0 {
                break;
            }
            let slot = first.checked_add(offset).ok_or(bad)?;
            A::read(contents, host_len(slot)).ok_or(bad)?;
            let symbol = if thunk & ordinal != 0 {
                Symbol::Ordinal(u16::try_from(thunk & 0xFFFF).map_err(|_| bad)?)
            } else {
                // 名前の前に 2 バイトのヒントがある。
                Symbol::Name(name_at(contents, u32::try_from(thunk).ok().and_then(|at| at.checked_add(2)).ok_or(bad)?)?)
            };
            if found.len() >= MAX_IMPORTS {
                return Err(bad);
            }
            found.push(Import { module: Rc::clone(&module), symbol, slot });
            index = index.checked_add(1).ok_or(bad)?;
        }
        descriptor = descriptor.checked_add(20).ok_or(bad)?;
    }
}
