//! 確保を数える大域のアロケータ: システムのアロケータへ渡し、確保の回数とバイト数を足していく
//! (解放は引かない)。sake-prof のコマンドが `#[global_allocator]` にし、記録器の
//! [`sake_meter::recorder::Allocs`] として読む。

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicU64, Ordering};
use std::alloc::System;

use sake_meter::u64_from_usize;
use sake_meter::recorder::{Allocated, Allocs};

/// 確保の回数。
static COUNT: AtomicU64 = AtomicU64::new(0);
/// 確保のバイト数。
static BYTES: AtomicU64 = AtomicU64::new(0);

/// 確保を数える大域のアロケータ。
#[derive(Clone, Copy, Debug, Default)]
pub struct Counting;

/// # 契約
/// - 前: なし
/// - 後: 確保の回数を一つ、バイト数を `bytes` 増やす (順序を問わない数)
/// - 変える: COUNT, BYTES
fn count(bytes: usize) {
    COUNT.fetch_add(1, Ordering::Relaxed);
    BYTES.fetch_add(u64_from_usize(bytes), Ordering::Relaxed);
}

// SAFETY: 全ての操作をそのままシステムのアロケータへ渡し、数を足すだけ。数を足すことは確保した
// メモリに触れない。
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        // SAFETY: 呼び出し側が GlobalAlloc::alloc の約束 (大きさが 0 でない layout) を守る。そのまま渡す。
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        // SAFETY: GlobalAlloc::alloc_zeroed の約束をそのまま渡す。
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` はこのアロケータ (つまりシステムのアロケータ) が同じ layout で返したもの。
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count(new_size);
        // SAFETY: `ptr` はシステムのアロケータが `layout` で返したもの。約束をそのまま渡す。
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

impl Allocs for Counting {
    fn totals(&self) -> Allocated {
        Allocated { count: COUNT.load(Ordering::Relaxed), bytes: BYTES.load(Ordering::Relaxed) }
    }
}
