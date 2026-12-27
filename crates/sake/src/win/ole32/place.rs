//! COM の表とオブジェクトの区画をゲストのメモリに置く。番地の幅はプロセスで決まる。

use kome::Resource;
use sake_kernel32_core::counts::RoundUp;
use sake_kernel32_core::memory::regions::Region;

use super::com::{Interface, Slot};
use crate::end::End;
use crate::guest::{GRANULE, PageLen, Va};
use crate::win::abi::{self, Guest as _};
use crate::win::api::{Api, Dll, Widths};
use crate::win::leaf::Shelf;
use crate::win::word::Word;
use crate::win::{Env, GateTarget, Windows, state};

/// 番地 `address` を `word` 幅の番地として置くバイト。
fn pointer_bytes(address: u32, word: Word) -> Vec<u8> {
    match word {
        Word::Narrow => address.to_le_bytes().to_vec(),
        Word::Wide => u64::from(address).to_le_bytes().to_vec(),
    }
}

/// オブジェクトの区画の大きさ。
const OBJECT: u32 = 16;

/// 今の領域に `len` バイトが収まるなら、先頭・次の位置・終わり (Flux は枝の合流で篩型を組めないので、判定を一つの関数に閉じる)。
///
/// # 契約
/// - 拒む: 収まらなければ (区画が無い・次の位置が表せない・終わりを超える) `None`
/// - 後: 今の領域の先頭から `len` バイトが終わりを超えずに収まるなら、先頭・次の位置・終わり @test(a_request_fits_only_up_to_the_end_of_the_area)
fn fits_in(cursor: Option<(u32, u32)>, len: u32) -> Option<(u32, u32, u32)> {
    let (next, end) = cursor?;
    let after = Region { base: next, len }.end()?;
    if after <= end { Some((next, after, end)) } else { None }
}

impl Windows {
    /// COM の領域から `len` バイト (16 の倍数に切り上げる) を確保する。
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32) -> Result<Result<u32, Resource>, End>)]
    fn com_bytes(&mut self, env: &mut Env<'_>, len: u32) -> Result<Result<u32, Resource>, End> {
        let len = RoundUp { value: len, unit: OBJECT }.apply().ok_or(state("COM の区画の大きさ"))?;
        if let Some((next, after, end)) = fits_in(self.own.ole32.com.cursor, len) {
            self.own.ole32.com.cursor = Some((after, end));
            return Ok(Ok(next));
        }
        if len > GRANULE {
            return Err(state("COM の区画が確保の粒度より大きい"));
        }
        let base = match self.allocate(env, PageLen::GRANULE, crate::win::kernel32::vm::Origin::Com)? {
            Ok(base) => base,
            Err(resource) => return Ok(Err(resource)),
        };
        let end = base.get().checked_add(GRANULE).ok_or(state("COM の領域の終わり"))?;
        self.own.ole32.com.cursor = Some((Region { base: base.get(), len }.end().ok_or(state("COM の区画"))?, end));
        Ok(Ok(base.get()))
    }

    /// インターフェイスの仮想関数の表を (無ければ置いて) 返す。
    #[flux_rs::spec(fn(&mut Self, &mut Env, &Interface) -> Result<Result<u32, Resource>, End>)]
    fn vtable(&mut self, env: &mut Env<'_>, interface: &'static Interface) -> Result<Result<u32, Resource>, End> {
        if let Some((_, addr)) = self.own.ole32.com.vtables.iter().find(|(placed, _)| *placed == interface) {
            return Ok(Ok(*addr));
        }
        if self.core.leaves.interface(interface.module, interface.name) != Some(interface) {
            return Err(state("DLL の一覧 (INTERFACES) に無いインターフェイス"));
        }
        let word = if self.is_wide() { Word::Wide } else { Word::Narrow };
        let mut words = Vec::new();
        for (at, slot) in interface.slots.iter().enumerate() {
            let module = || format!("{}.dll", interface.module.name());
            let target = match (slot, word) {
                (Slot::Api(_), Word::Narrow) => GateTarget::Method(interface, at),
                // x64 の呼び出しは引数をスロットで受けるので、両方の幅の処理だけを呼べる。
                (Slot::Api(api), Word::Wide) if api.widths != Widths::Narrow => GateTarget::PortableImport(api),
                (Slot::Api(api), Word::Wide) => GateTarget::Missing { module: module(), symbol: api.name.to_owned() },
                (Slot::Missing(name), _) => GateTarget::Missing { module: module(), symbol: (*name).to_owned() },
            };
            let gate = self.gate_address(target).ok_or(End::Limit(Resource::Objects))?;
            words.extend_from_slice(&pointer_bytes(gate, word));
        }
        let len = u32::try_from(words.len()).map_err(|_| state("仮想関数の表の大きさ"))?;
        let addr = match self.com_bytes(env, len)? {
            Ok(addr) => addr,
            Err(resource) => return Ok(Err(resource)),
        };
        if abi::write_bytes(self.core.process, env, Va::new(addr), &words).or_fault()?.is_err() {
            return Err(state("仮想関数の表を書けない"));
        }
        self.own.ole32.com.vtables.push((interface, addr));
        Ok(Ok(addr))
    }

    /// `interface` のオブジェクトの区画を作り、その番地 (ゲストに渡すポインタ) を返す。
    #[flux_rs::spec(fn(&mut Self, &mut Env, &Interface) -> Result<Result<u32, Resource>, End>)]
    pub(crate) fn com_new(&mut self, env: &mut Env<'_>, interface: &'static Interface) -> Result<Result<u32, Resource>, End> {
        let vtable = match self.vtable(env, interface)? {
            Ok(vtable) => vtable,
            Err(resource) => return Ok(Err(resource)),
        };
        let addr = match self.own.ole32.com.free.pop() {
            Some(addr) => addr,
            None => match self.com_bytes(env, OBJECT)? {
                Ok(addr) => addr,
                Err(resource) => return Ok(Err(resource)),
            },
        };
        let word = if self.is_wide() { Word::Wide } else { Word::Narrow };
        let mut bytes = pointer_bytes(vtable, word);
        bytes.resize(16, 0);
        if abi::write_bytes(self.core.process, env, Va::new(addr), &bytes).or_fault()?.is_err() {
            return Err(state("COM のオブジェクトを書けない"));
        }
        Ok(Ok(addr))
    }

    /// オブジェクトの区画を空ける (先頭の語を 0 にして、古いポインタからの呼び出しを捕まえる)。
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32) -> Result<(), End>)]
    pub(crate) fn com_free(&mut self, env: &mut Env<'_>, addr: u32) -> Result<(), End> {
        if abi::write_bytes(self.core.process, env, Va::new(addr), &[0u8; 16]).or_fault()?.is_err() {
            return Err(state("COM のオブジェクトを消せない"));
        }
        self.own.ole32.com.free.push(addr);
        Ok(())
    }
}

impl Shelf {
    /// `dll` の COM のインターフェイスの方法のうち、名前 `name` (`インターフェイス::方法`) の行 (保存した入口を読み戻すのに使う)。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: その名前の方法の行 @test(sake::guests x64d2dbasic::the_default_host_matches_windows)
    #[must_use]
    pub fn method_row(self, dll: Dll, name: &str) -> Option<&'static Api> {
        self.interfaces(dll).iter().find_map(|interface| {
            interface.slots.iter().find_map(|slot| match slot {
                Slot::Api(api) if api.name == name => Some(api),
                Slot::Api(_) | Slot::Missing(_) => None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::fits_in;

    /// 収まるのは、区画があり、次の位置に足しても表せて、終わりを超えないときだけ (ちょうど終わりまでは収まる)。
    #[test]
    fn a_request_fits_only_up_to_the_end_of_the_area() {
        assert_eq!(fits_in(None, 16), None);
        assert_eq!(fits_in(Some((0x100, 0x200)), 0x100), Some((0x100, 0x200, 0x200)));
        assert_eq!(fits_in(Some((0x100, 0x200)), 0x10), Some((0x100, 0x110, 0x200)));
        assert_eq!(fits_in(Some((0x100, 0x200)), 0x101), None);
        assert_eq!(fits_in(Some((u32::MAX - 1, u32::MAX)), 16), None);
    }
}
