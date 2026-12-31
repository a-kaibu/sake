//! mutex (kernel32 の `CreateMutex*`・`OpenMutex*`・`ReleaseMutex`)。待ちは [`sake_kernel32_core::wait::calls`]。作る・開く・閉じる規則は
//! [`crate::win::kernel32::named`] にある。
//!
//! 名前つきの mutex はイベントと共有する名前空間 ([`crate::win::kernel32::objects`]) から引き、同じ名前の `CreateMutexA` と `OpenMutexA` は同じ mutex の別のハンドルを返す。
//! 最後のハンドルを閉じると mutex と名前が消える。名前は大文字と小文字を区別し、開く権利はハンドルの
//! 使い方を変えない (SYNCHRONIZE だけのハンドルでも放せる、guest/namedmutex.golden)。
//!
//! 持ち主 (スレッド ID) と重ねて持った数をホストが持ち、kome の合図 (取ると消える、上限 1) は
//! 持ち主が無いときだけ 1 にする。持ち主が待ち直すと数を重ねて直ぐに戻り、他のスレッドは合図を待つ。
//! 合図を取ったスレッドが持ち主になる。持ったまま終わったスレッドの mutex は捨てられ (持ち主を外して
//! 合図を 1 にする)、次に持つスレッドへ一度だけ WAIT_ABANDONED を返す (guest/mutex.golden)。


use sake::win::kernel32::namespace::namespace;
use sake_kernel32_core::sync::creators::{create_mutex_a, create_mutex_w, create_mutex_ex_a, create_mutex_ex_w, open_mutex_a, open_mutex_w};
use sake::win::api::{Api, api};
use sake_kernel32_core::wait::calls::single::release_mutex;

/// mutex の関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "CreateMutexA", pure(namespace) create_mutex_a),
    api!(Kernel32, "CreateMutexW", pure(namespace) create_mutex_w),
    api!(Kernel32, "CreateMutexExA", pure(namespace) create_mutex_ex_a),
    api!(Kernel32, "CreateMutexExW", pure(namespace) create_mutex_ex_w),
    api!(Kernel32, "OpenMutexA", pure(namespace) open_mutex_a),
    api!(Kernel32, "OpenMutexW", pure(namespace) open_mutex_w),
    api!(Kernel32, "ReleaseMutex", pure(crate::wait::signaler) release_mutex),
];
