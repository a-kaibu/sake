//! `hash_create`・`hash_search` の、ゲストのメモリの上の表と、`arc4random_uniform`。決まりは [`sake_mac_core::strhash`]。
//!
//! 表は `{int size; node **buckets}`、節は `{char *key; void *data; node *next}` で、プログラムから読める。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::strhash::{self, Draw};
use sake_mem::guest::len64;
use sake_process::input::Input;

use super::Done;
use crate::calls::{Service, Stop};
use crate::end::{Case, End};

/// 一つの列をたどる節の数の上限 (輪になった列で止まる)。
const LONGEST_CHAIN: u32 = 1 << 20;

/// `hash_search` の、置き換えの関数の後に行うこと。
#[derive(Clone, Copy, Debug)]
pub(super) enum Found {
    /// `at` の内容を `datum` にして 0 を返す。
    Replace { at: u64, datum: u64 },
    /// そのまま返す。
    Answer(u64),
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    fn number(&mut self, at: u64) -> Result<u64, Stop> {
        let bytes = self.take(at, 8)?;
        <[u8; 8]>::try_from(bytes).map(u64::from_le_bytes).map_err(|_| Stop::Unmeasured(Case::Address))
    }

    /// `size` バイトを確保する。
    fn reserve(&mut self, size: u64) -> Result<u64, Stop> {
        match self.allocate(size)? {
            0 => Err(Stop::Unmeasured(Case::Heap)),
            at => Ok(at),
        }
    }

    /// `hash_create(size)`。
    pub(super) fn hash_create(&mut self, size: u64) -> Result<u64, Stop> {
        let [a, b, c, d, ..] = size.to_le_bytes();
        let Some(columns) = strhash::columns(i32::from_le_bytes([a, b, c, d])) else {
            return Ok(0);
        };
        let table = self.reserve(16)?;
        let room = u64::from(columns).saturating_mul(8);
        let buckets = self.reserve(room)?;
        self.clear(buckets, room)?;
        self.store(table, &u64::from(columns).to_le_bytes())?;
        self.store(table.wrapping_add(8), &buckets.to_le_bytes())?;
        Ok(table)
    }

    /// `hash_search(table, key, datum, replace)` の、関数を呼ぶ前まで。
    pub(super) fn hash_find(&mut self, table: u64, key: u64, datum: u64, replace: u64) -> Result<Done, Stop> {
        let [a, b, c, d, ..] = self.number(table)?.to_le_bytes();
        let buckets = self.number(table.wrapping_add(8))?;
        let text = self.whole(key)?;
        let column = strhash::column(&text, u32::from_le_bytes([a, b, c, d])).ok_or(Stop::Unmeasured(Case::Heap))?;
        let head = buckets.wrapping_add(u64::from(column).wrapping_mul(8));
        let mut node = self.number(head)?;
        for _ in 0..LONGEST_CHAIN {
            if node == 0 {
                return self.hash_add(head, text, datum);
            }
            let held = self.number(node)?;
            if self.whole(held)? == text {
                let slot = node.wrapping_add(8);
                let old = self.number(slot)?;
                // (在る鍵は、関数があれば `datum` が 0 でも置き換えて 0 を返し、無ければ何も変えず中身を返す)
                return Ok(self.hash_then(if replace == 0 { Found::Answer(old) } else { Found::Replace { at: slot, datum } }, replace, old));
            }
            node = self.number(node.wrapping_add(16))?;
        }
        Err(Stop::Unmeasured(Case::Heap))
    }

    fn hash_then(&mut self, then: Found, call: u64, old: u64) -> Done {
        self.libc.local.searches.push(then);
        Done::Call { at: call, args: [old, 0, 0, 0, 0] }
    }

    /// 無い鍵。`datum` が 0 なら足さない。足すなら列の先頭に置き、節を返す。
    fn hash_add(&mut self, head: u64, mut text: Vec<u8>, datum: u64) -> Result<Done, Stop> {
        if datum == 0 {
            return Ok(self.hash_then(Found::Answer(0), 0, 0));
        }
        let node = self.reserve(24)?;
        text.push(0);
        let key = self.reserve(len64(text.len()))?;
        self.store(key, &text)?;
        let next = self.number(head)?;
        for (offset, value) in [(0, key), (8, datum), (16, next)] {
            self.store(node.wrapping_add(offset), &value.to_le_bytes())?;
        }
        self.store(head, &node.to_le_bytes())?;
        Ok(self.hash_then(Found::Answer(node), 0, 0))
    }

    /// `hash_search` の続き。
    pub(super) fn hash_store(&mut self) -> Result<u64, Stop> {
        match self.libc.local.searches.pop() {
            Some(Found::Replace { at, datum }) => {
                self.store(at, &datum.to_le_bytes())?;
                Ok(0)
            }
            Some(Found::Answer(value)) => Ok(value),
            None => Err(Stop::End(crate::end::state("hash_search の続き"))),
        }
    }

    /// `arc4random_uniform(bound)`。
    pub(super) fn uniform(&mut self, bound: u64) -> Result<u64, Stop> {
        let [a, b, c, d, ..] = bound.to_le_bytes();
        let bound = u32::from_le_bytes([a, b, c, d]);
        loop {
            let mut drawn = [0; 4];
            self.input.random(&mut drawn).map_err(|error| Stop::End(End::Host(error)))?;
            if let Some(value) = strhash::uniform(Draw { bound, drawn: u32::from_le_bytes(drawn) }) {
                return Ok(u64::from(value));
            }
        }
    }
}
