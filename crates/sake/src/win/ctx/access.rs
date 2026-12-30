//! 文脈から借りる、隣の状態とゲストのメモリの読み出し。

use super::{Ctx, DllState};
use crate::end::End;
use crate::guest::Va;
use crate::win::{Core, Env, Reply};

impl<'e, D: DllState> Ctx<'_, 'e, D> {
    /// 自分の状態と、隣の葉の DLL の状態と、ゲストのメモリと kome の入口。
    pub fn neighbours(&mut self) -> (&mut D, &mut D::Side, &mut Env<'e>) {
        let (dll, _) = D::split(self.win, self.lent);
        (dll, self.side, self.env)
    }

    /// 自分の状態と、隣の葉の DLL の状態と、プロセスの核と、ゲストのメモリと kome の入口。
    pub fn surroundings(&mut self) -> (&mut D, &mut D::Side, &mut Core, &mut Env<'e>) {
        let (dll, core) = D::split(self.win, self.lent);
        (dll, self.side, core, self.env)
    }

    /// 貸し出した状態、プロセスの核、大域のアトムの表 (kernel32)、ゲストのメモリを同時に借りる。
    pub const fn lent_with_atoms(&mut self) -> (&mut D::Lent, &mut Core, &mut sake_kernel32_core::atoms::Atoms, &mut Env<'e>) {
        (self.lent, &mut self.win.core, &mut self.win.own.kernel32.atoms, self.env)
    }

    /// ゲストの `addr` から `len` バイトを読む。触れられなければ、呼んだ位置の access violation の答え。
    #[flux_rs::spec(fn(&mut Self, Va, usize) -> Result<Result<Vec<u8>, Reply>, End>)]
    pub fn read_vec_or_raise(&mut self, addr: Va, len: usize) -> Result<Result<Vec<u8>, Reply>, End> {
        crate::win::abi::Guest::or_raise(crate::win::abi::read_vec(self.win.core.process, self.env, addr, len), self.at)
    }
}
