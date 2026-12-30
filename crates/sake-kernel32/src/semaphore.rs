//! セマフォ (kernel32 の `CreateSemaphore*`・`OpenSemaphore*`。合図する `ReleaseSemaphore` の処理は [`sake_kernel32_core::wait::signals`])。作る・開く・閉じる規則は
//! [`sake::win::kernel32::named`] にある。

use sake::win::kernel32::namespace::namespace;
use sake_kernel32_core::sync::creators::{create_semaphore_a, create_semaphore_w, create_semaphore_ex_a, create_semaphore_ex_w, open_semaphore_a, open_semaphore_w};
use sake::win::api::{Api, api};
use sake_kernel32_core::wait::signals::release_semaphore;
use crate::event::signaling;

/// セマフォの関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "CreateSemaphoreA", narrow pure(namespace) create_semaphore_a),
    api!(Kernel32, "CreateSemaphoreW", pure(namespace) create_semaphore_w),
    api!(Kernel32, "CreateSemaphoreExA", narrow pure(namespace) create_semaphore_ex_a),
    api!(Kernel32, "CreateSemaphoreExW", narrow pure(namespace) create_semaphore_ex_w),
    api!(Kernel32, "OpenSemaphoreA", narrow pure(namespace) open_semaphore_a),
    api!(Kernel32, "OpenSemaphoreW", narrow pure(namespace) open_semaphore_w),
    api!(Kernel32, "ReleaseSemaphore", pure(signaling) release_semaphore),
];
