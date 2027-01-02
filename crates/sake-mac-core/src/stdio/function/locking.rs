//! mutex・rwlock・条件変数のホストの呼び出し。

/// `pthread_mutex*`・`pthread_rwlock_*`・`pthread_cond_*` の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locking {
    /// `pthread_mutexattr_init`
    AttributesInit,
    /// `pthread_mutexattr_destroy`
    AttributesDestroy,
    /// `pthread_mutexattr_settype`
    AttributesSetType,
    /// `pthread_mutex_init`
    MutexInit,
    /// `pthread_mutex_destroy`
    MutexDestroy,
    /// `pthread_mutex_lock`
    MutexLock,
    /// `pthread_mutex_trylock`
    MutexTryLock,
    /// `pthread_mutex_unlock`
    MutexUnlock,
    /// `pthread_rwlock_init`
    RwlockInit,
    /// `pthread_rwlock_destroy`
    RwlockDestroy,
    /// `pthread_rwlock_rdlock`
    RwlockRead,
    /// `pthread_rwlock_wrlock`
    RwlockWrite,
    /// `pthread_rwlock_unlock`
    RwlockUnlock,
    /// `pthread_cond_init`
    CondInit,
    /// `pthread_cond_signal`
    CondSignal,
    /// `pthread_cond_broadcast`
    CondBroadcast,
    /// `pthread_cond_timedwait`
    CondWait,
    /// `pthread_cond_destroy`
    CondDestroy,
}
