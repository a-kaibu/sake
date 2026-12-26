/*
 * スレッドの置き場の証明 (pool.c と threadpool.c) の共通部分: 土台 (lane.c) を本体のまま取り込み、kernel32 の関数と
 * kernelbase.c の関数を置く。眠る関数は、眠る間に他のスレッドがすること (関数を終える・待つスレッドが一回りする) を代わりにする。
 */
#define SAKE_PROOF 1
#include "../lane.c"

DWORD nondet_dword(void);
BOOL nondet_bool(void);
MILLIS nondet_millis(void);

static DWORD error_word;
static DWORD ticks;
static DWORD locked;
static HANDLE signalled;
static DWORD threads_started;
static DWORD allocated;
static DWORD released;
static BOOL scarce;
/* 眠る間に、待つスレッドが去らせる対象。 */
static Watch *departing;
/* 眠る間に、他のスレッドが関数を終える。証明ごとに置く。 */
static void others_finish(void);

DWORD WINAPI GetLastError(void) {
    return error_word;
}

void WINAPI SetLastError(DWORD code) {
    error_word = code;
}

DWORD WINAPI timeGetTime(void) {
    return ticks;
}

void WINAPI AcquireSRWLockExclusive(volatile DWORD *lock) {
    __CPROVER_assert(lock == &pool_lock && locked == 0, "錠を二重に取らない");
    locked = 1;
}

void WINAPI ReleaseSRWLockExclusive(volatile DWORD *lock) {
    __CPROVER_assert(lock == &pool_lock && locked == 1, "取った錠だけを手放す");
    locked = 0;
}

BOOL WINAPI SleepConditionVariableSRW(volatile DWORD *variable, volatile DWORD *lock, DWORD milliseconds, DWORD flags) {
    (void)milliseconds;
    __CPROVER_assert(lock == &pool_lock && locked == 1 && flags == 0, "錠を持って眠る");
    if (variable == &watchers_turned) {
        departing->watcher = 0;
    } else {
        others_finish();
    }
    error_word = nondet_dword();
    return TRUE;
}

void WINAPI WakeConditionVariable(volatile DWORD *variable) {
    (void)variable;
}

void WINAPI WakeAllConditionVariable(volatile DWORD *variable) {
    (void)variable;
}

/* 土台の他に始めてよいスレッドか。証明ごとに置く。 */
static BOOL other_start(THREAD_START start);

/* 新しいスレッドは、呼んだ関数が錠を手放すまで進まない。 */
HANDLE WINAPI CreateThread(LPVOID security, DWORD stack, THREAD_START start, LPVOID parameter, DWORD flags, DWORD *id) {
    (void)parameter;
    __CPROVER_assert(!security && !stack && !flags && !id, "既定の大きさで、すぐに動くスレッド");
    __CPROVER_assert(start == works || start == watches || start == waits || other_start(start), "土台の三つの関数と、置き場の決めた関数だけを始める");
    if (scarce && nondet_bool()) {
        error_word = nondet_dword();
        return 0;
    }
    threads_started++;
    return (HANDLE)4u;
}

HANDLE WINAPI CreateEventA(LPVOID security, BOOL manual, BOOL initial, LPCSTR name) {
    __CPROVER_assert(!security && !manual && !initial && !name, "起こすイベントは自動で戻り、合図なしで始まる");
    return scarce && nondet_bool() ? 0 : (HANDLE)8u;
}

BOOL WINAPI SetEvent(HANDLE event) {
    signalled = event;
    return TRUE;
}

BOOL WINAPI CloseHandle(HANDLE handle) {
    __CPROVER_assert(handle != 0, "取れたハンドルだけを閉じる");
    return TRUE;
}

DWORD WINAPI WaitForMultipleObjects(DWORD count, const HANDLE *objects, BOOL all, DWORD milliseconds) {
    (void)count;
    (void)objects;
    (void)all;
    (void)milliseconds;
    return nondet_dword();
}

void WINAPI CrtUnsupported(const char *api, const char *what) {
    (void)api;
    (void)what;
    __CPROVER_assume(0);
}

HANDLE WINAPI GetProcessHeap(void) {
    return (HANDLE)12u;
}

/* 呼ぶ前の、任意の最後のエラーと時刻。 */
static DWORD begin(void) {
    error_word = nondet_dword();
    ticks = nondet_dword();
    clock_now = nondet_millis();
    __CPROVER_assume(clock_now < (1ull << 62));
    return error_word;
}

