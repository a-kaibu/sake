//! 書いた所を数える、試験のメモリ。

use super::*;

/// 別名の頁: `page` の頁 (の始まりのアドレス) は `of` の頁と同じ実体を見せる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alias {
    /// 別名の頁の始まりのアドレス。
    pub page: u32,
    /// 実体の頁の始まりのアドレス。
    pub of: u32,
}

/// `addr` が別名の頁にあるなら、同じ実体の頁のアドレス。
const fn physical(alias: Option<Alias>, addr: u32) -> u32 {
    match alias {
        Some(alias) if addr >> PAGE_BITS == alias.page >> PAGE_BITS => addr.wrapping_sub(alias.page).wrapping_add(alias.of),
        Some(_) | None => addr,
    }
}

/// 試験のメモリ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ram {
    /// [`CODE`] からの内容。
    pub bytes: Vec<u8>,
    /// 命令の領域にも書けるか (自分を書き換えるプログラム)。
    pub code_writable: bool,
    /// 頁を、別の頁と同じ実体の別名にする (読み書きだけができる)。どちらへの書き込みも両方の頁の
    /// 世代を進める。
    pub alias: Option<Alias>,
    generations: Vec<u64>,
    /// [`END`] から後ろに足した命令の領域の終わり ([`Ram::with_far_code`]。足していなければ [`END`])。
    far_end: u32,
    /// 全ての頁の世代を進めた回数の和 (どの頁の世代が変わっても変わる)。
    advanced: u64,
}

impl Ram {
    /// 全て 0 のメモリ。
    #[must_use]
    pub fn new(code_writable: bool) -> Ram {
        let len = usize::clamped(END.wrapping_sub(CODE));
        let pages = usize::clamped(END >> PAGE_BITS);
        Ram { bytes: vec![0; len], code_writable, alias: None, generations: vec![0; pages], far_end: END, advanced: 0 }
    }

    /// [`END`] から `len` バイトを命令の領域 ([`CODE`] からの命令の領域と同じ許し) として足したメモリ。離れた番地に
    /// 置いた命令が要る試験 (つなぎの表の同じ所に落ちる番地は、0x2000 バイトの中には二つまでしか無い) に使う。
    #[must_use]
    pub fn with_far_code(code_writable: bool, len: u32) -> Ram {
        let mut ram = Ram::new(code_writable);
        ram.far_end = END.saturating_add(len);
        ram.bytes.resize(usize::clamped(ram.far_end.wrapping_sub(CODE)), 0);
        ram.generations.resize(usize::clamped(ram.far_end.div_ceil(1 << PAGE_BITS)), 0);
        ram
    }

    /// 頁 `page` (アドレスを [`PAGE_BITS`] だけずらした番号) の書き込みの世代。
    #[must_use]
    pub fn generation(&self, page: u32) -> u64 {
        usize::try_from(page).ok().and_then(|page| self.generations.get(page)).copied().unwrap_or(0)
    }

    /// どれかの頁の書き込みの世代を進めた回数の和。同じ値の間は、どの頁の世代も変わっていない。
    #[must_use]
    pub const fn advanced(&self) -> u64 {
        self.advanced
    }

    /// `addr` の頁の書き込みの世代。
    #[must_use]
    pub fn generation_of(&self, addr: u32) -> u64 {
        self.generation(addr >> PAGE_BITS)
    }

    /// 命令の領域の内容。
    #[must_use]
    pub fn code(&self) -> &[u8] {
        self.bytes.get(..usize::clamped(DATA.wrapping_sub(CODE))).unwrap_or(&[])
    }

    /// 命令の領域の内容 (書き換える)。
    pub fn code_mut(&mut self) -> &mut [u8] {
        let len = usize::clamped(DATA.wrapping_sub(CODE));
        self.bytes.get_mut(..len).unwrap_or(&mut [])
    }

    /// データの領域の内容 (書き換える)。
    pub fn data_mut(&mut self) -> &mut [u8] {
        let start = usize::clamped(DATA.wrapping_sub(CODE));
        self.bytes.get_mut(start..).unwrap_or(&mut [])
    }

    /// データの領域を乱数で埋める。
    pub fn randomize_data(&mut self, rng: &mut Rng) {
        for byte in self.data_mut() {
            *byte = rng.byte();
        }
    }

    /// `addr` から `len` バイトを `access` で使えるなら、続くバイトの内容の中の位置 (頁ごとに実体が違うので、頁の境で
    /// 続かないことがある)。
    fn check(&self, addr: u32, len: usize, access: Access) -> Result<impl Iterator<Item = usize> + use<>, MemFault> {
        for offset in 0..u32::try_from(len).map_err(|_| MemFault { addr, access, cause: Cause::NotPresent })? {
            let Some(at) = addr.checked_add(offset) else { return Err(MemFault { addr, access, cause: Cause::NotPresent }) };
            if !(CODE..self.far_end).contains(&at) {
                return Err(MemFault { addr: at, access, cause: Cause::NotPresent });
            }
            let code = !(DATA..END).contains(&at);
            let denied = match access {
                Access::Read => false,
                Access::Write => code && !self.code_writable,
                Access::Execute => !code,
            };
            if denied {
                return Err(MemFault { addr: at, access, cause: Cause::Protection });
            }
        }
        let alias = self.alias;
        Ok((0..len).zip(addr..).filter_map(move |(_, at)| usize::try_from(physical(alias, at).wrapping_sub(CODE)).ok()))
    }

    /// `addr` の頁と、同じ実体を見せる頁の番号。
    fn pages(&self, addr: u32) -> [Option<u32>; 2] {
        let page = addr >> PAGE_BITS;
        let other = match self.alias.map(|alias| (alias.page >> PAGE_BITS, alias.of >> PAGE_BITS)) {
            Some((alias, of)) if page == alias => Some(of),
            Some((alias, of)) if page == of => Some(alias),
            Some(_) | None => None,
        };
        [Some(page), other]
    }

    fn read(&self, out: &mut [u8], addr: u32, access: Access) -> Result<(), MemFault> {
        for (at, slot) in self.check(addr, out.len(), access)?.zip(out) {
            *slot = *self.bytes.get(at).ok_or(MemFault { addr, access, cause: Cause::NotPresent })?;
        }
        Ok(())
    }
}

impl Bus for Ram {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.read(out, addr, Access::Read)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.read(out, addr, Access::Execute)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let places = self.check(addr, data.len(), Access::Write)?;
        let fault = MemFault { addr, access: Access::Write, cause: Cause::NotPresent };
        for (at, byte) in places.zip(data) {
            *self.bytes.get_mut(at).ok_or(fault)? = *byte;
        }
        for offset in 0..u32::try_from(data.len()).map_err(|_| fault)? {
            for page in self.pages(addr.wrapping_add(offset)).into_iter().flatten() {
                if let Some(generation) = usize::try_from(page).ok().and_then(|page| self.generations.get_mut(page)) {
                    *generation = generation.wrapping_add(1);
                    self.advanced = self.advanced.wrapping_add(1);
                }
            }
        }
        Ok(())
    }
}
