//! 像の写像 (`SEC_IMAGE`) の読み方と、置き直した中身。

use flux_rs::attrs::spec;
use kome::{Access, Prot};
use sake_save::Save;

use super::{Feature, Image, PeError, Width, host_len, parse_image, u16_at, u32_at};

/// 共有する節の印 (`IMAGE_SCN_MEM_SHARED`)。
const SHARED: u32 = 0x1000_0000;

/// 像の節のページの権限 (読み込んだ像の節の権限は、読み・書き・実行の組だけ)。状態として保存できる形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct PageRights {
    /// 読める。
    pub read: bool,
    /// 書ける。
    pub write: bool,
    /// 実行できる。
    pub execute: bool,
}

impl PageRights {
    /// 権限 `prot` の読み・書き・実行。
    #[must_use]
    pub const fn of(prot: Prot) -> PageRights {
        PageRights { read: prot.allows(Access::Read), write: prot.allows(Access::Write), execute: prot.allows(Access::Execute) }
    }

    /// 同じ読み・書き・実行を許す権限。
    #[must_use]
    pub fn prot(self) -> Prot {
        let mut prot = Prot::NONE;
        for (given, access) in [(self.read, Access::Read), (self.write, Access::Write), (self.execute, Access::Execute)] {
            if given {
                prot = prot.with(access);
            }
        }
        prot
    }
}

/// 写像する像を解析する。DLL でも実行ファイルでもよい。
///
/// # Errors
/// [`parse`](super::parse) と同じ。
pub fn parse_mapped<A: Width>(file: &[u8]) -> Result<Image<A>, PeError> {
    match parse_image(file, false) {
        Err(PeError::Unsupported(Feature::Dll)) => parse_image(file, true),
        other => other,
    }
}

/// どれかの節が、見え方の間で共有する節か。見出しを読めなければ `None`。
#[must_use]
pub fn has_shared_section(file: &[u8]) -> Option<bool> {
    let pe = host_len(u32_at(file, 0x3C)?);
    let count = usize::from(u16_at(file, pe.checked_add(6)?)?);
    let table = pe.checked_add(24)?.checked_add(usize::from(u16_at(file, pe.checked_add(20)?)?))?;
    for index in 0..count {
        let at = index.checked_mul(40)?.checked_add(table)?.checked_add(36)?;
        if u32_at(file, at)? & SHARED != 0 {
            return Some(true);
        }
    }
    Some(false)
}

/// 内容の中の番地一つの場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// 内容の先頭からの位置。
    pub at: u32,
    /// 番地の幅 (8 以下)。
    pub bytes: u32,
}

/// 内容の `slot` の番地に `delta` を足す。内容の外なら `None` (何も変えない)。
#[must_use]
#[spec(fn(&mut [u8], Slot, u64) -> Option<()>)]
pub fn add_at(contents: &mut [u8], slot: Slot, delta: u64) -> Option<()> {
    let mut value = [0; 8];
    let len = host_len(slot.bytes);
    if len > value.len() {
        return None;
    }
    let place = contents.get_mut(host_len(slot.at)..).and_then(|tail| tail.get_mut(..len))?;
    value.iter_mut().zip(place.iter()).for_each(|(to, from)| *to = *from);
    let moved = u64::from_le_bytes(value).wrapping_add(delta);
    place.iter_mut().zip(moved.to_le_bytes()).for_each(|(to, from)| *to = from);
    Some(())
}

/// 基底 `base` へ置き直した内容とページの権限。再配置を施し、見出しの `ImageBase` を `base` にする。
///
/// 場所がイメージの外か、`base` が望む基底でないのに置き直せないイメージなら `None`。
#[must_use]
pub fn rebased<A: Width>(image: Image<A>, base: u32) -> Option<(Vec<u8>, Vec<Option<Prot>>)> {
    let Image { preferred_base, relocatable, mut contents, pages, relocations, low_relocations, .. } = image;
    let delta = u64::from(base).wrapping_sub(preferred_base.wide());
    if delta == 0 {
        return Some((contents, pages));
    }
    if !relocatable {
        return None;
    }
    for (places, bytes) in [(&relocations, A::BYTES), (&low_relocations, u32::BYTES)] {
        for &at in places {
            add_at(&mut contents, Slot { at, bytes }, delta)?;
        }
    }
    // ImageBase は任意ヘッダの 28 バイト目 (PE32) か 24 バイト目 (PE32+)。任意ヘッダは "PE\0\0" の 24 バイト後。
    let field = if A::BYTES == 8 { 48 } else { 52 };
    let at = u32_at(&contents, 0x3C)?.checked_add(field)?;
    let place = contents.get_mut(host_len(at)..)?.get_mut(..host_len(A::BYTES))?;
    place.iter_mut().zip(u64::from(base).to_le_bytes()).for_each(|(to, from)| *to = from);
    Some((contents, pages))
}
