/*
 * sake の kernelbase.dll: Windows (Vista 以降) の ntdll・kernelbase がユーザーモードだけで済ませる kernel32 の
 * 関数と、winmm の timeGetTime、user32 の PeekMessageA の「列が空」の答えを、ゲストの中で動く C で作る。互換層の境界を出ないので、呼び出しはゲストのコードと同じ速さで済む。
 * 互換層 (モジュール sake) を呼ぶのは、錠・条件変数・一度だけの初期化で待つ・起こすときと、TLS の追加の欄を取るとき
 * など、ゲストの中だけで済まないときだけ。kernel32 の同じ名前の関数は、互換層がここの export に結びつける (crates/sake/src/win/userland.rs)。
 *
 * どの関数も Windows 実機と同じ結果になることを、guest/critsec.golden・slots.golden などの行で確かめる
 * (docs/crt.toml の台帳が、関数ごとに確かめた行を持つ)。
 *
 * クリティカルセクションの LockCount は Windows と同じ形: 0 ビット目が 1 なら持ち主が無く、1 ビット目が 1 なら
 * 起こしたスレッドが無く、残りのビットは待つスレッドの数の 1 の補数を 4 倍した値。一度でもスレッドが待った
 * セクションは LockSemaphore を -1 にしておく。抜けるときに待つスレッドがあり、起こしたスレッドが無ければ
 * 一つを起こし、起きたスレッドは待つ数から抜けて入り直す (起こしたスレッドへ所有を渡さない)。
 */

typedef unsigned int DWORD;
typedef int BOOL;
typedef long LONG;
typedef void *HANDLE;
typedef void *LPVOID;
typedef unsigned int UINT;
typedef void *HWND;

#define WINAPI __stdcall
#define IMPORT __declspec(dllimport)
#define TRUE 1
#define FALSE 0

typedef struct {
    DWORD debug_info;
    volatile LONG lock_count;
    DWORD recursion_count;
    DWORD owning_thread;
    DWORD lock_semaphore;
    DWORD spin_count;
} CRITICAL_SECTION;

/*
 * 証明 (guest/crt/proofs/kernelbase.c、CBMC) はこのファイルを SAKE_PROOF を定義して取り込み、互換層の口と
 * スレッド環境 (teb・set_teb) を自分で置く。どの関数の本体も、ビルドする DLL と同じ文のまま確かめる。
 */
#ifdef SAKE_PROOF
#undef IMPORT
#define IMPORT
#endif

/* 互換層の口 (guest/sake.def)。 */
IMPORT void WINAPI CrtUnsupported(const char *api, const char *what);
IMPORT void WINAPI SectionWait(CRITICAL_SECTION *section);
IMPORT void WINAPI SectionWake(CRITICAL_SECTION *section);
/*
 * 番地ごとの待つスレッドの列 (crates/sake/src/win/kernel32/park.rs)。ParkEnter は `*address` が `expected` のときだけ
 * `desired` に変えて呼んだスレッドを列の終わりに加え、TRUE を返す (他は何もせずに FALSE)。ParkWait は加えたスレッドが
 * 起こされるまで待って TRUE、`milliseconds` で時間切れなら列から外れて FALSE。ParkWake は列の先頭から `how` の数だけ
 * 起こす。ParkWait と ParkWake は、列が空になれば `*address` の `mark` のビットを 0 にする。
 */
IMPORT BOOL WINAPI ParkEnter(volatile DWORD *address, DWORD expected, DWORD desired, BOOL exclusive);
IMPORT BOOL WINAPI ParkWait(volatile DWORD *address, DWORD milliseconds, DWORD mark);
IMPORT void WINAPI ParkWake(volatile DWORD *address, DWORD how, DWORD mark);
/* `address` から `size` バイト (1・2・4・8) が `compare` と同じときだけ、呼んだスレッドを `address` の列の終わりに加えて TRUE (他は何もせずに FALSE)。 */
IMPORT BOOL WINAPI ParkMatching(const volatile void *address, const volatile void *compare, DWORD size);
IMPORT void WINAPI RaiseStatus(DWORD status);
/* 番号 `status`・引数 `byte` (スタックのバイトの番地) の例外をベクタ化されたハンドラだけに見せて、プロセスを `status` で終える。 */
IMPORT void WINAPI ReportFailure(DWORD status, const volatile unsigned char *byte);
IMPORT BOOL WINAPI TlsExpand(DWORD index, LPVOID value);
IMPORT BOOL WINAPI PeekMessageHost(void *msg, HWND hwnd, UINT first, UINT last, UINT flags);

/* スレッド環境 (TEB) の欄の位置。 */
#define TEB_PROCESS_ID 0x20u
#define TEB_THREAD_ID 0x24u
#define TEB_PEB 0x30u
#define TEB_LAST_ERROR 0x34u
#define TEB_TLS_SLOTS 0xE10u
#define TEB_TLS_EXPANSION 0xF94u
/*
 * user32 の予約の欄 (User32Reserved) の最初の語: 0 でなければ、互換層がこのスレッドで TEB_PEEK_WINDOW の
 * ウィンドウの選び方 (番号の範囲なし) の PeekMessageA が空だと確かめた後で、まだ互換層へ入っていない
 * (互換層へ入る口とタイマーの期限が 0 に戻す。crates/sake/src/win/user32/peek.rs)。
 */
#define TEB_PEEK_EMPTY 0xACu
/* User32Reserved の二つ目の語: 空と確かめた PeekMessageA の hwnd (0 は全て、0xFFFFFFFF はスレッドへのものだけ)。 */
#define TEB_PEEK_WINDOW 0xB0u
/*
 * User32Reserved の三つ目と四つ目の語: 互換層がこのスレッドを実行する前に置く、今の時刻の GetTickCount と
 * timeGetTime の値。互換層の時刻は実行権の切れ目でしか進まないので、実行の間は変わらない
 * (crates/sake/src/win/userland.rs の show_clock)。
 */
#define TEB_TICK_COUNT 0xB4u
#define TEB_TIME_MILLIS 0xB8u

/* プロセス環境 (PEB) の BeingDebugged の欄 (1 バイト) の位置。 */
#define PEB_BEING_DEBUGGED 2u

/* TLS の番号: スレッド環境に直接置く 64 個と、追加の欄の 1024 個。 */
#define TLS_DIRECT 64u
#define TLS_ALL 1088u

#define ERROR_SUCCESS 0u
/*
 * EnterCriticalSection・LeaveCriticalSection は値を返さないと書かれるが、Windows では ntdll の
 * RtlEnterCriticalSection・RtlLeaveCriticalSection へ転送され、EAX に STATUS_SUCCESS (0) が残る。
 */
#define STATUS_SUCCESS 0
#define STATUS_PENDING 0x103u
#define STATUS_UNSUCCESSFUL 0xC0000001u
#define STATUS_INVALID_PARAMETER_2 0xC00000F0u
#define STATUS_INVALID_PARAMETER_3 0xC00000F1u
#define ERROR_GEN_FAILURE 31u
#define ERROR_INVALID_PARAMETER 87u
#define ERROR_TIMEOUT 1460u
#define STATUS_RESOURCE_NOT_OWNED 0xC0000264u
#define INFINITE 0xFFFFFFFFu

/* ParkWake の起こす数: 先頭の一つ、全て、先頭が排他なら一つで共有なら続く共有の全て。 */
#define PARK_ONE 0u
#define PARK_ALL 1u
#define PARK_LOCK 2u

/* PeekMessageA の扱う旗 (他の旗は互換層が扱わない旗として止める)。 */
#define PM_REMOVE 1u
#define PM_NOYIELD 2u

/* LockCount のビット。 */
#define UNLOCKED 1
#define NONE_WOKEN 2
#define WAITER 4
/* 一度でもスレッドが待ったセクションの LockSemaphore。 */
#define CONTENDED 0xFFFFFFFFu

#ifdef SAKE_PROOF
static DWORD teb(DWORD offset);
static void set_teb(DWORD offset, DWORD value);
static void break_here(void);
/* 証明では、二つの比べを一つの分岐にする印 (コンパイラへの指示で、値を変えない) を置かない。 */
#define ONE_BRANCH(value) ((void)(value))
#else
/* スレッド環境の `offset` の 4 バイト。 */
static DWORD teb(DWORD offset) {
    DWORD value;
    __asm__ volatile("movl %%fs:(%1), %0" : "=r"(value) : "r"(offset) : "memory");
    return value;
}

/* スレッド環境の `offset` の 4 バイトを `value` にする。 */
static void set_teb(DWORD offset, DWORD value) {
    __asm__ volatile("movl %1, %%fs:(%0)" : : "r"(offset), "r"(value) : "memory");
}

/* ブレークポイントの例外を起こす。 */
static void break_here(void) {
    __asm__ volatile("int3");
}

/* 値 `value` をコンパイラから隠し、それを使う比べを一つの分岐のまま残させる (値は変えない)。 */
#define ONE_BRANCH(value) __asm__("" : "+r"(value))
#endif

/* LockCount が `expected` なら `desired` にする (LOCK CMPXCHG)。変えたか。 */
static BOOL swap_lock(CRITICAL_SECTION *section, LONG expected, LONG desired) {
    return __sync_bool_compare_and_swap(&section->lock_count, expected, desired) ? TRUE : FALSE;
}

/* 持ち主が無ければ入る (持ち主と回数を書く)、自分が持ち主なら回数を足す。入れたか。 */
static BOOL enter_if_free(CRITICAL_SECTION *section, DWORD me) {
    for (;;) {
        LONG old = section->lock_count;
        if (old & UNLOCKED) {
            if (swap_lock(section, old, old & ~UNLOCKED)) {
                section->owning_thread = me;
                section->recursion_count = 1;
                return TRUE;
            }
            continue;
        }
        if (section->owning_thread == me) {
            section->recursion_count++;
            return TRUE;
        }
        return FALSE;
    }
}

/* 入れなかったときの続き: 入れるまで、待つスレッドに数えて待つ。 */
static void __attribute__((noinline)) enter_slowly(CRITICAL_SECTION *section, DWORD me) {
    for (;;) {
        LONG old;
        if (enter_if_free(section, me)) {
            return;
        }
        old = section->lock_count;
        if (old & UNLOCKED) {
            continue;
        }
        /* 待つスレッドに数えてから待つ (数える前に抜けたスレッドは、この数を見て起こす)。 */
        if (!swap_lock(section, old, old - WAITER)) {
            continue;
        }
        section->lock_semaphore = CONTENDED;
        SectionWait(section);
        /* 起こされた: 待つ数から抜け、起こしたスレッドの印 (起こした側が 0 にした 1 ビット目) を戻す。 */
        __sync_fetch_and_add(&section->lock_count, WAITER + NONE_WOKEN);
    }
}

/*
 * 速い道は分岐を一つにする (翻訳したコードではブロックの数が出入りの数になる): LockCount の 0 ビット目が
 * 1 だったときだけ一致する値 (old | UNLOCKED) と比べて 0 ビット目を落とす。合わなければ遅い道。
 */
LONG WINAPI EnterCriticalSection(CRITICAL_SECTION *section) {
    DWORD me = teb(TEB_THREAD_ID);
    LONG old = section->lock_count;
    if (__builtin_expect(swap_lock(section, old | UNLOCKED, old & ~UNLOCKED), 1)) {
        section->owning_thread = me;
        section->recursion_count = 1;
        return STATUS_SUCCESS;
    }
    enter_slowly(section, me);
    return STATUS_SUCCESS;
}

BOOL WINAPI TryEnterCriticalSection(CRITICAL_SECTION *section) {
    return enter_if_free(section, teb(TEB_THREAD_ID));
}

/* 持ち主と回数を外した後の続き: 待つスレッドがあり、起こしたスレッドが無ければ一つ起こす。 */
static void __attribute__((noinline)) release_slowly(CRITICAL_SECTION *section) {
    for (;;) {
        LONG old = section->lock_count;
        DWORD waiters = (~(DWORD)old) >> 2;
        BOOL wake = waiters != 0 && (old & NONE_WOKEN) ? TRUE : FALSE;
        LONG next = (old | UNLOCKED) & ~(wake ? NONE_WOKEN : 0);
        if (swap_lock(section, old, next)) {
            if (wake) {
                SectionWake(section);
            }
            return;
        }
    }
}

/* 入り直した分を抜けるか、持っていないスレッドが抜ける。 */
static void __attribute__((noinline)) leave_slowly(CRITICAL_SECTION *section, DWORD me) {
    if (section->owning_thread != me) {
        CrtUnsupported("LeaveCriticalSection", "持っていないスレッドが抜ける");
        return;
    }
    if (--section->recursion_count != 0) {
        return;
    }
    section->owning_thread = 0;
    release_slowly(section);
}

/*
 * 速い道: 自分が一度だけ入っているなら、持ち主と回数を外し、待つスレッドの無い LockCount (-2) を -1 にする。
 * 待つスレッドがあれば (比べた値が合わなければ) 起こすかを決める続きへ。
 */
LONG WINAPI LeaveCriticalSection(CRITICAL_SECTION *section) {
    DWORD me = teb(TEB_THREAD_ID);
    DWORD other = (section->owning_thread ^ me) | (section->recursion_count ^ 1u);
    /* 二つの比べを一つの分岐にしておく (コンパイラが分岐二つに分けない)。 */
    ONE_BRANCH(other);
    if (__builtin_expect(other != 0, 0)) {
        leave_slowly(section, me);
        return STATUS_SUCCESS;
    }
    section->recursion_count = 0;
    section->owning_thread = 0;
    if (__builtin_expect(!swap_lock(section, ~UNLOCKED, ~0), 0)) {
        release_slowly(section);
    }
    return STATUS_SUCCESS;
}

DWORD WINAPI GetLastError(void) {
    return teb(TEB_LAST_ERROR);
}

void WINAPI SetLastError(DWORD code) {
    set_teb(TEB_LAST_ERROR, code);
}

DWORD WINAPI GetCurrentThreadId(void) {
    return teb(TEB_THREAD_ID);
}

DWORD WINAPI GetCurrentProcessId(void) {
    return teb(TEB_PROCESS_ID);
}

/*
 * Windows の kernelbase と同じく、TEB が指すプロセス環境の BeingDebugged の 1 バイトを返す (sake はデバッガを
 * 付けないので 0)。互換層の表の入口と違い、export の番地にゲストが読める命令があるので、関数の命令のバイト列を
 * 読んで書き換えを見張る体験版 (GetProcAddress で番地を得て先頭の 16 バイトを写す) も動く。
 */
BOOL WINAPI IsDebuggerPresent(void) {
    const unsigned char *peb = (const unsigned char *)teb(TEB_PEB);
    return (BOOL)peb[PEB_BEING_DEBUGGED];
}

/*
 * int3 の例外の番地は関数の中の int3 で、ハンドラが Eip を int3 の次へ進めれば、呼び出し元へ戻る
 * (guest/kernmisc.golden の break.*)。
 */
void WINAPI DebugBreak(void) {
    break_here();
}

LPVOID WINAPI TlsGetValue(DWORD index) {
    DWORD value;
    if (index < TLS_DIRECT) {
        value = teb(TEB_TLS_SLOTS + index * 4u);
    } else if (index < TLS_ALL) {
        const DWORD *expansion = (const DWORD *)teb(TEB_TLS_EXPANSION);
        /* まだ書いていないスレッドには追加の欄が無く、値は 0。 */
        value = expansion ? expansion[index - TLS_DIRECT] : 0;
    } else {
        set_teb(TEB_LAST_ERROR, ERROR_INVALID_PARAMETER);
        return 0;
    }
    /* 成功でも最後のエラーを 0 にする (0 の値と失敗を見分けるため)。 */
    set_teb(TEB_LAST_ERROR, ERROR_SUCCESS);
    return (LPVOID)value;
}

DWORD WINAPI GetTickCount(void) {
    return teb(TEB_TICK_COUNT);
}

/* winmm の timeGetTime。 */
DWORD WINAPI timeGetTime(void) {
    return teb(TEB_TIME_MILLIS);
}

BOOL WINAPI TlsSetValue(DWORD index, LPVOID value) {
    if (index < TLS_DIRECT) {
        set_teb(TEB_TLS_SLOTS + index * 4u, (DWORD)value);
        return TRUE;
    }
    if (index < TLS_ALL) {
        DWORD *expansion = (DWORD *)teb(TEB_TLS_EXPANSION);
        if (expansion) {
            expansion[index - TLS_DIRECT] = (DWORD)value;
            return TRUE;
        }
        /* このスレッドで初めて追加の番号へ書く: 欄を取るのは互換層 (取れなければ FALSE と最後のエラー)。 */
        return TlsExpand(index, value);
    }
    set_teb(TEB_LAST_ERROR, ERROR_INVALID_PARAMETER);
    return FALSE;
}

/*
 * 互換層が同じ hwnd の選び方 (番号の範囲なし) を空と確かめた後で互換層へ入っていなければ、その hwnd とどの
 * 番号の範囲でも取り出せるものは無い (送られたメッセージ・投函・入力・描き直し・タイマーのどれも、互換層へ
 * 入る口を通るかタイマーの期限が来るまで増えず、ウィンドウも互換層へ入らずには壊れない)。そのときだけ境界を
 * 出ずに 0 を返す (互換層の空の答えと同じく、MSG にも最後のエラーにも触れない)。他の hwnd は、ハンドルが
 * 正しいかを互換層が確かめる。
 */
BOOL WINAPI PeekMessageA(void *msg, HWND hwnd, UINT first, UINT last, UINT flags) {
    /* 三つの条件 (空と確かめた hwnd、扱う旗だけ、印がある) を一つの分岐にする (翻訳したコードではブロックの数が出入りの数になる)。 */
    DWORD slow = ((DWORD)hwnd ^ teb(TEB_PEEK_WINDOW)) | (flags & ~(PM_REMOVE | PM_NOYIELD)) | (DWORD)(teb(TEB_PEEK_EMPTY) == 0);
    ONE_BRANCH(slow);
    if (__builtin_expect(slow == 0, 1)) {
        return FALSE;
    }
    return PeekMessageHost(msg, hwnd, first, last, flags);
}

/*
 * 細い読み書きの錠 (SRWLOCK)。語の形は Windows と同じく、空きは 0、排他は 1、共有は持つスレッドの数の 16 倍に 1 を
 * 足した値。待つスレッドがある間は 1 ビット目を立てる (Windows はこのとき、待つスレッドのスタックの中の列を指す)。
 * 錠を手放すスレッドは待つスレッドを起こすだけで、錠を渡さない (起きたスレッドは取り直す)。
 */
#define RW_LOCKED 1u
#define RW_WAITED 2u
#define RW_SHARE 16u

/* 条件変数の、待つスレッドがある印 (待つスレッドが無ければ語は 0)。 */
#define CONDITION_WAITED 2u

/* `*address` が `expected` なら `desired` にする (LOCK CMPXCHG)。変えたか。 */
static BOOL swap_word(volatile DWORD *address, DWORD expected, DWORD desired) {
    return __sync_bool_compare_and_swap(address, expected, desired) ? TRUE : FALSE;
}

/* 語が `old` の錠を取った後の語。取れなければ 0。待つスレッドがある共有の錠には、新しい共有は入らずに並ぶ。 */
static DWORD taken_lock(DWORD old, BOOL exclusive) {
    if (exclusive) {
        return old & RW_LOCKED ? 0u : old | RW_LOCKED;
    }
    if ((old & RW_LOCKED) && (old < RW_SHARE || (old & RW_WAITED))) {
        return 0u;
    }
    return (old + RW_SHARE) | RW_LOCKED;
}

/* 待たずに取れれば取る。取れたか。 */
static BOOL try_lock(volatile DWORD *lock, BOOL exclusive) {
    for (;;) {
        DWORD old = *lock;
        DWORD next = taken_lock(old, exclusive);
        if (next == 0) {
            return FALSE;
        }
        if (swap_word(lock, old, next)) {
            return TRUE;
        }
    }
}

/* 取れるまで、列に加わって待つ。 */
static void __attribute__((noinline)) lock_slowly(volatile DWORD *lock, BOOL exclusive) {
    while (!try_lock(lock, exclusive)) {
        DWORD old = *lock;
        /* 語を読んだ後で錠が空いていれば、列に加わらずに取り直す。 */
        if (taken_lock(old, exclusive) == 0 && ParkEnter(lock, old, old | RW_WAITED, exclusive)) {
            ParkWait(lock, INFINITE, RW_WAITED);
        }
    }
}

/* 待つスレッドがあれば起こす。 */
static void wake_lock(volatile DWORD *lock, DWORD old) {
    if (old & RW_WAITED) {
        ParkWake(lock, PARK_LOCK, RW_WAITED);
    }
}

/* 排他で手放す。Windows と同じく、持っているかを確かめずに 1 を引く (空きの錠の語は 0xFFFFFFFF になる)。 */
static void __attribute__((noinline)) unlock_exclusive_slowly(volatile DWORD *lock) {
    wake_lock(lock, __sync_fetch_and_sub(lock, RW_LOCKED));
}

/*
 * 共有で手放す。待つスレッドが無ければ、Windows と同じく共有で持たれているかを確かめずに数を減らす (排他の錠の語は
 * 0xFFFFFFF1 になる)。最後の一つなら空ける。
 */
static void __attribute__((noinline)) unlock_shared_slowly(volatile DWORD *lock) {
    for (;;) {
        DWORD old = *lock;
        DWORD next = old - RW_SHARE;
        if (!(old & RW_LOCKED)) {
            RaiseStatus(STATUS_RESOURCE_NOT_OWNED);
            return;
        }
        if (old == (RW_SHARE | RW_LOCKED) || ((old & RW_WAITED) && old < 2u * RW_SHARE)) {
            next = old & RW_WAITED;
        }
        if (swap_word(lock, old, next)) {
            if (next == RW_WAITED) {
                wake_lock(lock, next);
            }
            return;
        }
    }
}

void WINAPI InitializeSRWLock(volatile DWORD *lock) {
    *lock = 0;
}

void WINAPI AcquireSRWLockExclusive(volatile DWORD *lock) {
    if (__builtin_expect(!swap_word(lock, 0, RW_LOCKED), 0)) {
        lock_slowly(lock, TRUE);
    }
}

void WINAPI AcquireSRWLockShared(volatile DWORD *lock) {
    if (__builtin_expect(!swap_word(lock, 0, RW_SHARE | RW_LOCKED), 0)) {
        lock_slowly(lock, FALSE);
    }
}

BOOL WINAPI TryAcquireSRWLockExclusive(volatile DWORD *lock) {
    return try_lock(lock, TRUE);
}

BOOL WINAPI TryAcquireSRWLockShared(volatile DWORD *lock) {
    return try_lock(lock, FALSE);
}

void WINAPI ReleaseSRWLockExclusive(volatile DWORD *lock) {
    if (__builtin_expect(!swap_word(lock, RW_LOCKED, 0), 0)) {
        unlock_exclusive_slowly(lock);
    }
}

void WINAPI ReleaseSRWLockShared(volatile DWORD *lock) {
    if (__builtin_expect(!swap_word(lock, RW_SHARE | RW_LOCKED, 0), 0)) {
        unlock_shared_slowly(lock);
    }
}

/* 条件変数: 錠を手放す前に列へ加わるので、手放してから眠るまでの間に起こされても失わない。 */
static void join_condition(volatile DWORD *variable) {
    DWORD old;
    do {
        old = *variable;
    } while (!ParkEnter(variable, old, old | CONDITION_WAITED, FALSE));
}

/* 起こされたか。最後のエラーは、起こされれば 0、時間切れなら ERROR_TIMEOUT。 */
static BOOL slept(BOOL woken) {
    set_teb(TEB_LAST_ERROR, woken ? ERROR_SUCCESS : ERROR_TIMEOUT);
    return woken;
}

void WINAPI InitializeConditionVariable(volatile DWORD *variable) {
    *variable = 0;
}

void WINAPI WakeConditionVariable(volatile DWORD *variable) {
    if (*variable != 0) {
        ParkWake(variable, PARK_ONE, CONDITION_WAITED);
    }
}

void WINAPI WakeAllConditionVariable(volatile DWORD *variable) {
    if (*variable != 0) {
        ParkWake(variable, PARK_ALL, CONDITION_WAITED);
    }
}

BOOL WINAPI SleepConditionVariableCS(volatile DWORD *variable, CRITICAL_SECTION *section, DWORD milliseconds) {
    BOOL woken;
    join_condition(variable);
    LeaveCriticalSection(section);
    woken = ParkWait(variable, milliseconds, CONDITION_WAITED);
    EnterCriticalSection(section);
    return slept(woken);
}

/* `flags` の CONDITION_VARIABLE_LOCKMODE_SHARED (1) は、錠を共有で持っている印。 */
BOOL WINAPI SleepConditionVariableSRW(volatile DWORD *variable, volatile DWORD *lock, DWORD milliseconds, DWORD flags) {
    BOOL woken;
    if (flags & ~1u) {
        set_teb(TEB_LAST_ERROR, ERROR_INVALID_PARAMETER);
        return FALSE;
    }
    join_condition(variable);
    if (flags) {
        ReleaseSRWLockShared(lock);
    } else {
        ReleaseSRWLockExclusive(lock);
    }
    woken = ParkWait(variable, milliseconds, CONDITION_WAITED);
    if (flags) {
        AcquireSRWLockShared(lock);
    } else {
        AcquireSRWLockExclusive(lock);
    }
    return slept(woken);
}

/*
 * 番地の値を待つ。値を比べるのと列に加わるのを互換層が一度に済ませるので、比べてから眠るまでの間に起こされても
 * 失わない。4 バイトまでの値は、列に加わる前にゲストの中でも比べ、違えば互換層へ入らない。
 */
static BOOL differs(const volatile void *address, const volatile void *compare, DWORD size) {
    switch (size) {
    case 1:
        return *(const volatile unsigned char *)address != *(const volatile unsigned char *)compare;
    case 2:
        return *(const volatile unsigned short *)address != *(const volatile unsigned short *)compare;
    case 4:
        return *(const volatile DWORD *)address != *(const volatile DWORD *)compare;
    default:
        return FALSE;
    }
}

BOOL WINAPI WaitOnAddress(volatile void *address, void *compare, DWORD size, DWORD milliseconds) {
    if (size != 1 && size != 2 && size != 4 && size != 8) {
        set_teb(TEB_LAST_ERROR, ERROR_INVALID_PARAMETER);
        return FALSE;
    }
    if (differs(address, compare, size) || !ParkMatching(address, compare, size) || ParkWait((volatile DWORD *)address, milliseconds, 0u)) {
        return TRUE;
    }
    set_teb(TEB_LAST_ERROR, ERROR_TIMEOUT);
    return FALSE;
}

void WINAPI WakeByAddressSingle(void *address) {
    ParkWake((volatile DWORD *)address, PARK_ONE, 0u);
}

void WINAPI WakeByAddressAll(void *address) {
    ParkWake((volatile DWORD *)address, PARK_ALL, 0u);
}

/*
 * 一度だけの初期化 (INIT_ONCE)。語の下の 2 ビットは、0 が始めていない、1 が一つのスレッドが初期化している
 * (他は待つ)、2 が終えた (残りのビットが文脈)、3 がどのスレッドも初期化してよい (非同期)。待つスレッドがある間は
 * 2 ビット目 (値 4) を立てる。
 */
#define ONCE_STATE 3u
#define ONCE_FRESH 0u
#define ONCE_RUNNING 1u
#define ONCE_DONE 2u
#define ONCE_ASYNC 3u
#define ONCE_WAITED 4u

#define INIT_ONCE_CHECK_ONLY 1u
#define INIT_ONCE_ASYNC 2u
#define INIT_ONCE_INIT_FAILED 4u

typedef BOOL(WINAPI *ONCE_FUNCTION)(volatile DWORD *once, LPVOID parameter, LPVOID *context);

/* 失敗の `status` を最後のエラーにして FALSE (RtlNtStatusToDosError)。 */
static BOOL refuse_status(DWORD status) {
    set_teb(TEB_LAST_ERROR, status == STATUS_UNSUCCESSFUL ? ERROR_GEN_FAILURE : ERROR_INVALID_PARAMETER);
    return FALSE;
}

/*
 * 初期化を始める (ntdll の RtlRunOnceBeginInitialize)。呼んだスレッドが初期化するなら STATUS_PENDING、終えていれば文脈を
 * 渡して STATUS_SUCCESS、他は失敗の番号。
 */
static DWORD begin_once(volatile DWORD *once, DWORD flags, LPVOID *context) {
    BOOL async = flags & INIT_ONCE_ASYNC ? TRUE : FALSE;
    if ((flags & ~(INIT_ONCE_CHECK_ONLY | INIT_ONCE_ASYNC)) || flags == (INIT_ONCE_CHECK_ONLY | INIT_ONCE_ASYNC)) {
        return STATUS_INVALID_PARAMETER_2;
    }
    for (;;) {
        DWORD old = *once;
        DWORD phase = old & ONCE_STATE;
        if (phase == ONCE_DONE) {
            if (context) {
                *context = (LPVOID)(old & ~ONCE_STATE);
            }
            return STATUS_SUCCESS;
        }
        if (flags & INIT_ONCE_CHECK_ONLY) {
            return STATUS_UNSUCCESSFUL;
        }
        if (phase == ONCE_FRESH) {
            if (swap_word(once, old, async ? ONCE_ASYNC : ONCE_RUNNING)) {
                return STATUS_PENDING;
            }
            continue;
        }
        if (async != (phase == ONCE_ASYNC ? TRUE : FALSE)) {
            return STATUS_INVALID_PARAMETER_2;
        }
        if (async) {
            return STATUS_PENDING;
        }
        if (ParkEnter(once, old, old | ONCE_WAITED, FALSE)) {
            ParkWait(once, INFINITE, 0u);
        }
    }
}

/* 始めた初期化を終える (ntdll の RtlRunOnceComplete)。STATUS_SUCCESS か失敗の番号。 */
static DWORD complete_once(volatile DWORD *once, DWORD flags, DWORD value) {
    DWORD next = flags & INIT_ONCE_INIT_FAILED ? 0u : value | ONCE_DONE;
    BOOL async = flags & INIT_ONCE_ASYNC ? TRUE : FALSE;
    if ((flags & ~(INIT_ONCE_ASYNC | INIT_ONCE_INIT_FAILED)) || flags == (INIT_ONCE_ASYNC | INIT_ONCE_INIT_FAILED)) {
        return STATUS_INVALID_PARAMETER_2;
    }
    if ((value & ONCE_STATE) || (next == 0 && value != 0)) {
        return STATUS_INVALID_PARAMETER_3;
    }
    for (;;) {
        DWORD old = *once;
        DWORD phase = old & ONCE_STATE;
        if (phase == ONCE_FRESH || phase == ONCE_DONE) {
            return STATUS_UNSUCCESSFUL;
        }
        if (async != (phase == ONCE_ASYNC ? TRUE : FALSE)) {
            return STATUS_INVALID_PARAMETER_2;
        }
        if (swap_word(once, old, next)) {
            if (phase == ONCE_RUNNING && (old & ONCE_WAITED)) {
                ParkWake(once, PARK_ALL, 0u);
            }
            return STATUS_SUCCESS;
        }
    }
}

void WINAPI InitOnceInitialize(volatile DWORD *once) {
    *once = 0;
}

BOOL WINAPI InitOnceBeginInitialize(volatile DWORD *once, DWORD flags, BOOL *pending, LPVOID *context) {
    DWORD status = begin_once(once, flags, context);
    if (status != STATUS_SUCCESS && status != STATUS_PENDING) {
        return refuse_status(status);
    }
    *pending = status == STATUS_PENDING ? TRUE : FALSE;
    return TRUE;
}

BOOL WINAPI InitOnceComplete(volatile DWORD *once, DWORD flags, LPVOID context) {
    DWORD status = complete_once(once, flags, (DWORD)context);
    return status == STATUS_SUCCESS ? TRUE : refuse_status(status);
}

/* 始められないか終えられなければ、Windows と同じくプロセスを終える (RtlRunOnceExecuteOnce)。 */
BOOL WINAPI InitOnceExecuteOnce(volatile DWORD *once, ONCE_FUNCTION function, LPVOID parameter, LPVOID *context) {
    DWORD status = begin_once(once, 0, context);
    BOOL made = TRUE;
    if (status == STATUS_PENDING) {
        /* 文脈を受け取らない呼び出しでは、関数にも NULL を渡し、語の文脈は 0 になる。 */
        made = function(once, parameter, context) ? TRUE : FALSE;
        status = made ? complete_once(once, 0, context ? (DWORD)*context : 0u) : complete_once(once, INIT_ONCE_INIT_FAILED, 0u);
    }
    if (status != STATUS_SUCCESS) {
        /* 引数は、Windows と同じくスタックの語の最後のバイトの番地 (guest/oncefatal.golden の parameter)。 */
        volatile DWORD reported = 0;
        ReportFailure(status, (const volatile unsigned char *)&reported + 3);
        /* 例外のハンドラが「続ける」と答えたときだけ戻る。 */
        return FALSE;
    }
    return made;
}
