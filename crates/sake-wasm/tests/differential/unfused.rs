//! wasmi の実行器を、積和が一度丸めと確かめられていない実行器として見せる。翻訳は積和を誤差の無い変形で組む。

use sake_guestmem::WidePage;
use sake_guestmem::backing::Backing;
use sake_guestmem::region::RegionSource;
use sake_isa::Addr64;
use sake_wasm::abi::{Running, Slot};
use sake_wasm::batch::Batch;
use sake_wasm::dispatch::{Chain, Loader};
use sake_wasm::fusion::MultiplyAdd;
use sake_wasm::wide::dispatch::{Arch, Called, Engine};
use sake_wasmi::wide::Wasmi;
use sake_wasmi::{Block, Failure, WasmiRegion};

/// 積和の丸め方だけを隠した [`Wasmi`]。
pub(super) struct Unfused<I>(pub(super) Wasmi<I>);

impl<I: Arch> RegionSource for Unfused<I> {
    type Region = WasmiRegion;

    fn region(&mut self) -> WasmiRegion {
        self.0.region()
    }
}

impl<I: Arch> Loader<Addr64> for Unfused<I> {
    type Module = Block;
    type Error = Failure;

    fn instantiate(&mut self, batch: &Batch) -> Result<Vec<Block>, Failure> {
        self.0.instantiate(batch)
    }

    fn link(&mut self, slot: Slot, start: Addr64, module: &Block) -> Result<(), Failure> {
        self.0.link(slot, start, module)
    }

    fn unlink(&mut self) {
        self.0.unlink();
    }

    fn unlink_slot(&mut self, slot: Slot) {
        self.0.unlink_slot(slot);
    }

    fn release(&mut self, module: Block) {
        self.0.release(module);
    }

    fn held(&self) -> usize {
        self.0.held()
    }
}

impl<I: Arch> Engine<I> for Unfused<I> {
    const SHARES_GUEST: bool = false;

    fn multiply_add(&mut self) -> MultiplyAdd {
        MultiplyAdd::Unproven
    }

    fn call<B: Backing<Addr64, WidePage>>(&mut self, module: &Block, cpu: &mut I::Cpu, bus: &mut B, budget: u64, code: Running<Addr64, WidePage>, chain: &Chain<Addr64, WidePage>) -> Result<Called, Failure> {
        self.0.call(module, cpu, bus, budget, code, chain)
    }
}
