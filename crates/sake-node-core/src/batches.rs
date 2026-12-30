//! V8 に持たせている module と、その Wasm のバイト数。

use sake_ordered::BTreeMap;

/// JavaScript の側の module の番号。
pub type Module = i32;

/// まとめて読み込んだ Wasm と、そこから作った module。V8 は関数が一つでも残っていればまとめた Wasm の全体を持つので、最後の
/// module が返されるまで全体を数える。
#[derive(Clone, Debug, Default)]
pub struct Batches {
    /// 返されていない module から、その入ったまとまりの識別へ。
    modules: BTreeMap<Module, u64>,
    /// まとまりの識別から、その Wasm のバイト数と、まだ返されていない module の数へ。
    batches: BTreeMap<u64, (usize, usize)>,
    /// 次のまとまりの識別。
    next: u64,
    /// 返されていない module のある、まとまりの Wasm のバイト数の合計。
    held: usize,
}

impl Batches {
    /// 何も読み込んでいない。
    ///
    /// # 契約
    /// - 後: 持っている module もバイト数も無い @test(a_batch_is_held_until_its_last_module_is_returned)
    #[must_use]
    pub const fn new() -> Batches {
        Batches { modules: BTreeMap::new(), batches: BTreeMap::new(), next: 0, held: 0 }
    }

    /// `bytes` バイトの Wasm から `modules` を読み込んだ。
    ///
    /// # 契約
    /// - 後: `modules` を持ち、[`Batches::held`] は `bytes` 増える。`modules` が空なら何も持たない @test(a_batch_is_held_until_its_last_module_is_returned)
    #[flux_rs::spec(fn(&mut Self, usize, &[Module]) -> ())]
    pub fn load(&mut self, bytes: usize, modules: &[Module]) {
        if modules.is_empty() {
            return;
        }
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        self.batches.insert(id, (bytes, modules.len()));
        self.held = self.held.saturating_add(bytes);
        for module in modules {
            self.modules.insert(*module, id);
        }
    }

    /// `module` を返した。
    ///
    /// # 契約
    /// - 後: `module` を持たない。同じまとまりの最後の module なら、[`Batches::held`] はそのバイト数だけ減る。持っていない番号なら何もしない @test(a_batch_is_held_until_its_last_module_is_returned)
    #[flux_rs::spec(fn(&mut Self, Module) -> ())]
    pub fn release(&mut self, module: Module) {
        let Some(id) = self.modules.remove(&module) else { return };
        let Some((bytes, live)) = self.batches.get_mut(&id) else { return };
        *live = live.saturating_sub(1);
        if *live == 0 {
            self.held = self.held.saturating_sub(*bytes);
            self.batches.remove(&id);
        }
    }

    /// V8 が持っている Wasm のバイト数。
    ///
    /// # 契約
    /// - 後: 返されていない module のあるまとまりのバイト数の合計 @test(a_batch_is_held_until_its_last_module_is_returned)
    #[must_use]
    pub const fn held(&self) -> usize {
        self.held
    }

    /// 返されていない module の全てを取り出す。
    ///
    /// # 契約
    /// - 後: 番号の順の module。後は何も持たない @test(a_batch_is_held_until_its_last_module_is_returned)
    pub fn take(&mut self) -> Vec<Module> {
        core::mem::take(self).modules.into_keys().collect()
    }
}

#[cfg(test)]
mod tests;
