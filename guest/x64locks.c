/*
 * x64 のヒープ・クリティカルセクション・細い読み書きの錠・条件変数・一度だけの初期化・スレッドごとの記憶域・スレッドの縦断シナリオ:
 *
 * - ヒープの番地は 16 の倍数で、大きさは 64 ビットで返る。
 * - クリティカルセクションは 40 バイトの構造で、待つスレッドがある間の欄も書く。
 * - 錠と条件変数の語は 8 バイト。
 * - スレッドごとの記憶域には 64 ビットの値が入り、番号 64 からの値もスレッドごと。
 * - 新しいスレッドは、入口の番地と引数、自分のスタックとスレッド環境、初めの内容の __declspec(thread) で始まる。
 *
 * 待ちの確かめ方は critsec.c と同じ: 持つ間は 200 ミリ秒の間に終わらず、抜けると終わる。
 */
#include "out.h"

typedef unsigned long long QWORD;

typedef struct {
    QWORD debug_info;
    DWORD lock_count;
    DWORD recursion_count;
    QWORD owning_thread;
    QWORD lock_semaphore;
    QWORD spin_count;
} CRITICAL_SECTION;
_Static_assert(sizeof(CRITICAL_SECTION) == 40, "CRITICAL_SECTION の大きさ");

typedef BOOL(WINAPI *ONCE)(QWORD *once, LPVOID parameter, LPVOID *context);

IMPORT void WINAPI InitializeCriticalSection(CRITICAL_SECTION *section);
IMPORT BOOL WINAPI InitializeCriticalSectionAndSpinCount(CRITICAL_SECTION *section, DWORD spin);
IMPORT BOOL WINAPI InitializeCriticalSectionEx(CRITICAL_SECTION *section, DWORD spin, DWORD flags);
IMPORT void WINAPI DeleteCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *section);
IMPORT BOOL WINAPI TryEnterCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI LeaveCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI InitializeSRWLock(QWORD *lock);
IMPORT void WINAPI AcquireSRWLockExclusive(QWORD *lock);
IMPORT void WINAPI AcquireSRWLockShared(QWORD *lock);
IMPORT void WINAPI ReleaseSRWLockExclusive(QWORD *lock);
IMPORT void WINAPI ReleaseSRWLockShared(QWORD *lock);
IMPORT unsigned char WINAPI TryAcquireSRWLockExclusive(QWORD *lock);
IMPORT unsigned char WINAPI TryAcquireSRWLockShared(QWORD *lock);
IMPORT void WINAPI InitializeConditionVariable(QWORD *variable);
IMPORT void WINAPI WakeConditionVariable(QWORD *variable);
IMPORT void WINAPI WakeAllConditionVariable(QWORD *variable);
IMPORT BOOL WINAPI SleepConditionVariableCS(QWORD *variable, CRITICAL_SECTION *section, DWORD milliseconds);
IMPORT BOOL WINAPI SleepConditionVariableSRW(QWORD *variable, QWORD *lock, DWORD milliseconds, DWORD flags);
IMPORT void WINAPI InitOnceInitialize(QWORD *once);
IMPORT BOOL WINAPI InitOnceExecuteOnce(QWORD *once, ONCE function, LPVOID parameter, LPVOID *context);
IMPORT BOOL WINAPI InitOnceBeginInitialize(QWORD *once, DWORD flags, BOOL *pending, LPVOID *context);
IMPORT BOOL WINAPI InitOnceComplete(QWORD *once, DWORD flags, LPVOID context);
IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT HANDLE WINAPI HeapCreate(DWORD flags, SIZE_T initial, SIZE_T maximum);
IMPORT BOOL WINAPI HeapDestroy(HANDLE heap);
IMPORT LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, SIZE_T size);
IMPORT LPVOID WINAPI HeapReAlloc(HANDLE heap, DWORD flags, LPVOID block, SIZE_T size);
IMPORT BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, LPVOID block);
IMPORT SIZE_T WINAPI HeapSize(HANDLE heap, DWORD flags, const void *block);
IMPORT SIZE_T WINAPI HeapCompact(HANDLE heap, DWORD flags);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT DWORD WINAPI SuspendThread(HANDLE thread);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT DWORD WINAPI WaitForSingleObjectEx(HANDLE handle, DWORD milliseconds, BOOL alertable);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from, HANDLE handle, HANDLE to, HANDLE *copy, DWORD access, BOOL inherit, DWORD options);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);

#define MARK 0x1234u
#define ROUNDS 500u
#define BLOCKED 200u
#define WIDE 0x123456789ABCDEF0ULL
#define OUT_OF_INDEXES 0xFFFFFFFFu
#define ALL 1088
#define SUSPENDED 4u

/* TLS のディレクトリ (IMAGE_TLS_DIRECTORY64)。C の実行時ライブラリが無いので自分で置く。 */
typedef struct {
    void *start;
    void *end;
    DWORD *index;
    const void *callbacks;
    DWORD zero_fill;
    DWORD characteristics;
} TLS_DIRECTORY;
DWORD _tls_index = 0;
__attribute__((section(".tls"))) char _tls_start = 0;
__attribute__((section(".tls$ZZZ"))) char _tls_end = 0;
__attribute__((used)) const TLS_DIRECTORY _tls_used = {&_tls_start, &_tls_end, &_tls_index, NULL, 0, 0};
static __declspec(thread) DWORD own = 0x1234u;

static CRITICAL_SECTION section;
static QWORD lock;
static QWORD variable;
static HANDLE started;
static volatile DWORD total;

static QWORD teb(DWORD at) {
    QWORD value;
    __asm__("movq %%gs:(%1), %0" : "=r"(value) : "r"((QWORD)at));
    return value;
}

static void line_wide(const char *name, QWORD value) {
    put(name);
    put("=");
    put_hex((DWORD)(value >> 32));
    put(" ");
    put_hex((DWORD)value);
    put("\r\n");
}

/* 終わりを待ち、終了コードを書く。 */
static void finish(const char *name, HANDLE thread) {
    DWORD code = 0;
    DWORD waited = WaitForSingleObject(thread, INFINITE);
    GetExitCodeThread(thread, &code);
    CloseHandle(thread);
    put(name);
    put(" waited=");
    put_hex(waited);
    put(" code=");
    put_hex(code);
    put("\r\n");
}

static HANDLE start(THREAD_START body, LPVOID parameter) {
    return CreateThread(NULL, 0, body, parameter, 0, NULL);
}

static DWORD same(const unsigned char *bytes, DWORD len, DWORD value) {
    DWORD i;
    for (i = 0; i < len; i++) {
        if (bytes[i] != value) {
            return 0;
        }
    }
    return 1;
}

static void fill(unsigned char *bytes, DWORD len, unsigned char value) {
    DWORD i;
    for (i = 0; i < len; i++) {
        bytes[i] = value;
    }
}

static void heaps(void) {
    HANDLE heap = HeapCreate(0, 0, 0);
    unsigned char *blocks[40];
    unsigned char *big;
    DWORD low = 0;
    DWORD sizes = 1;
    DWORD kept = 1;
    DWORD i;
    line("heap", heap != NULL && heap != GetProcessHeap());
    for (i = 0; i < 40; i++) {
        blocks[i] = HeapAlloc(heap, 0, i);
        low |= (DWORD)(QWORD)blocks[i];
        sizes &= HeapSize(heap, 0, blocks[i]) == i;
        fill(blocks[i], i, (unsigned char)i);
    }
    line("heap.align", low & 15u);
    line("heap.sizes", sizes);
    low = 0;
    for (i = 0; i < 40; i++) {
        blocks[i] = HeapReAlloc(heap, 8, blocks[i], 3 * i + 1);
        low |= (DWORD)(QWORD)blocks[i];
        kept &= same(blocks[i], i, i) && same(blocks[i] + i, 2 * i + 1, 0);
    }
    line("heap.grown.align", low & 15u);
    line("heap.grown.kept", kept);
    big = HeapAlloc(heap, 8, 0x100000);
    line("heap.big.align", (DWORD)(QWORD)big & 15u);
    line("heap.big.zero", same(big, 0x100000, 0));
    line_wide("heap.big.size", HeapSize(heap, 0, big));
    line("heap.big.free", (DWORD)HeapFree(heap, 0, big));
    for (i = 0; i < 40; i++) {
        kept &= (DWORD)HeapFree(heap, 0, blocks[i]);
    }
    line("heap.free", kept);
    line("heap.compact", HeapCompact(heap, 0) != 0);
    line("heap.destroy", (DWORD)HeapDestroy(heap));
    big = HeapAlloc(GetProcessHeap(), 0, 24);
    line("process.align", (DWORD)(QWORD)big & 15u);
    line_wide("process.size", HeapSize(GetProcessHeap(), 0, big));
    line("process.free", (DWORD)HeapFree(GetProcessHeap(), 0, big));
}

static void fields(const char *when) {
    put(when);
    put(" lock_count=");
    put_hex(section.lock_count);
    put(" recursion_count=");
    put_hex(section.recursion_count);
    put(" owner_is_me=");
    put_hex(section.owning_thread == GetCurrentThreadId());
    put(" owner_is_zero=");
    put_hex(section.owning_thread == 0);
    put("\r\n");
}

static DWORD WINAPI waiter(LPVOID parameter) {
    DWORD tried = (DWORD)TryEnterCriticalSection(&section);
    (void)parameter;
    SetEvent(started);
    EnterCriticalSection(&section);
    tried = tried << 8 | section.recursion_count << 4 | (section.owning_thread == GetCurrentThreadId());
    LeaveCriticalSection(&section);
    return tried;
}

static DWORD WINAPI counter(LPVOID parameter) {
    DWORD i;
    for (i = 0; i < ROUNDS; i++) {
        DWORD seen;
        DWORD spin;
        if (parameter != NULL) {
            AcquireSRWLockExclusive(&lock);
        } else {
            EnterCriticalSection(&section);
        }
        /* 読んでから書くまでの間を空け、排他が無ければ他のスレッドの数え上げを失う。 */
        seen = total;
        for (spin = 0; spin < 64u; spin++) {
            __asm__ volatile("" ::: "memory");
        }
        total = seen + 1u;
        if (parameter != NULL) {
            ReleaseSRWLockExclusive(&lock);
        } else {
            LeaveCriticalSection(&section);
        }
    }
    return 0;
}

static void count(const char *name, LPVOID parameter) {
    HANDLE a;
    HANDLE b;
    total = 0;
    a = start(counter, parameter);
    b = start(counter, parameter);
    WaitForSingleObject(a, INFINITE);
    WaitForSingleObject(b, INFINITE);
    CloseHandle(a);
    CloseHandle(b);
    line(name, total);
}

static void sections(void) {
    HANDLE thread;
    InitializeCriticalSection(&section);
    fields("section.init");
    line_wide("section.debug_info", section.debug_info);
    line_wide("section.spin_count", section.spin_count);
    EnterCriticalSection(&section);
    EnterCriticalSection(&section);
    fields("section.twice");
    line("section.try", (DWORD)TryEnterCriticalSection(&section));
    LeaveCriticalSection(&section);
    LeaveCriticalSection(&section);
    started = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = start(waiter, NULL);
    line("section.started", WaitForSingleObject(started, INFINITE));
    line("section.blocked", WaitForSingleObject(thread, BLOCKED));
    fields("section.contended");
    LeaveCriticalSection(&section);
    finish("section.waiter", thread);
    fields("section.after");
    count("section.total", NULL);
    DeleteCriticalSection(&section);
    line("section.deleted", section.debug_info == 0 && section.lock_count == 0 && section.recursion_count == 0 && section.owning_thread == 0 && section.lock_semaphore == 0 && section.spin_count == 0);
    line("section.spin", (DWORD)InitializeCriticalSectionAndSpinCount(&section, 4000));
    line_wide("section.spin.count", section.spin_count);
    DeleteCriticalSection(&section);
    line("section.ex", (DWORD)InitializeCriticalSectionEx(&section, 0, 0));
    line_wide("section.ex.spin", section.spin_count);
}

static DWORD WINAPI exclusive(LPVOID parameter) {
    DWORD tried = TryAcquireSRWLockExclusive(&lock) << 4 | TryAcquireSRWLockShared(&lock);
    (void)parameter;
    SetEvent(started);
    AcquireSRWLockExclusive(&lock);
    ReleaseSRWLockExclusive(&lock);
    return tried;
}

static DWORD WINAPI sleeper(LPVOID parameter) {
    DWORD got;
    if (parameter != NULL) {
        EnterCriticalSection(&section);
        SetEvent(started);
        got = (DWORD)SleepConditionVariableCS(&variable, &section, INFINITE);
        LeaveCriticalSection(&section);
    } else {
        AcquireSRWLockExclusive(&lock);
        SetEvent(started);
        got = (DWORD)SleepConditionVariableSRW(&variable, &lock, INFINITE, 0);
        ReleaseSRWLockExclusive(&lock);
    }
    return got;
}

static void locks(void) {
    HANDLE thread;
    HANDLE other;
    lock = ~0ULL;
    InitializeSRWLock(&lock);
    line_wide("srw.init", lock);
    AcquireSRWLockExclusive(&lock);
    line_wide("srw.exclusive", lock);
    thread = start(exclusive, NULL);
    WaitForSingleObject(started, INFINITE);
    line("srw.blocked", WaitForSingleObject(thread, BLOCKED));
    ReleaseSRWLockExclusive(&lock);
    finish("srw.waiter", thread);
    AcquireSRWLockShared(&lock);
    line("srw.shared.try", TryAcquireSRWLockShared(&lock));
    line_wide("srw.shared", lock);
    ReleaseSRWLockShared(&lock);
    ReleaseSRWLockShared(&lock);
    line_wide("srw.free", lock);
    count("srw.total", &lock);

    variable = ~0ULL;
    InitializeConditionVariable(&variable);
    line_wide("condition.init", variable);
    SetLastError(MARK);
    AcquireSRWLockExclusive(&lock);
    line("condition.timeout", (DWORD)SleepConditionVariableSRW(&variable, &lock, 10, 0));
    line("condition.error", GetLastError());
    line_wide("condition.lock", lock);
    ReleaseSRWLockExclusive(&lock);
    thread = start(sleeper, NULL);
    WaitForSingleObject(started, INFINITE);
    AcquireSRWLockExclusive(&lock);
    ReleaseSRWLockExclusive(&lock);
    line("condition.asleep", WaitForSingleObject(thread, BLOCKED));
    WakeConditionVariable(&variable);
    finish("condition.woken", thread);
    thread = start(sleeper, &section);
    WaitForSingleObject(started, INFINITE);
    other = start(sleeper, &section);
    WaitForSingleObject(started, INFINITE);
    EnterCriticalSection(&section);
    LeaveCriticalSection(&section);
    WakeAllConditionVariable(&variable);
    finish("condition.all.first", thread);
    finish("condition.all.second", other);
    line_wide("condition.after", variable);
}

static DWORD ran;

static BOOL WINAPI initialize(QWORD *once, LPVOID parameter, LPVOID *context) {
    (void)once;
    ran++;
    *context = (LPVOID)((QWORD)parameter + 0x10);
    return TRUE;
}

static void once(void) {
    QWORD word = ~0ULL;
    LPVOID context = NULL;
    BOOL pending = 7;
    InitOnceInitialize(&word);
    line_wide("once.init", word);
    line("once.first", (DWORD)InitOnceExecuteOnce(&word, initialize, (LPVOID)WIDE, &context));
    line_wide("once.context", (QWORD)context);
    context = NULL;
    line("once.second", (DWORD)InitOnceExecuteOnce(&word, initialize, NULL, &context));
    line_wide("once.context2", (QWORD)context);
    line("once.ran", ran);
    line_wide("once.word", word);
    word = 0;
    line("once.begin", (DWORD)InitOnceBeginInitialize(&word, 0, &pending, &context));
    line("once.pending", (DWORD)pending);
    line("once.complete", (DWORD)InitOnceComplete(&word, 0, (LPVOID)WIDE));
    line("once.again", (DWORD)InitOnceBeginInitialize(&word, 0, &pending, &context));
    line("once.done", (DWORD)pending);
    line_wide("once.context3", (QWORD)context);
}

static DWORD slot;
static QWORD fresh;

static DWORD WINAPI other_slot(LPVOID parameter) {
    fresh = (QWORD)TlsGetValue(slot);
    TlsSetValue(slot, parameter);
    return TlsGetValue(slot) == parameter;
}

/* 番号 index の値がスレッドごとであること。 */
static void slot_of(const char *name, DWORD index) {
    HANDLE thread;
    slot = index;
    SetLastError(MARK);
    put(name);
    line_wide(".fresh", (QWORD)TlsGetValue(index));
    put(name);
    line(".error", GetLastError());
    put(name);
    line(".set", (DWORD)TlsSetValue(index, (LPVOID)WIDE));
    fresh = 1;
    thread = start(other_slot, &slot);
    put(name);
    finish(".thread", thread);
    put(name);
    line_wide(".thread.fresh", fresh);
    put(name);
    line_wide(".mine", (QWORD)TlsGetValue(index));
}

static void slots(void) {
    static DWORD taken[ALL];
    DWORD high = OUT_OF_INDEXES;
    DWORD used = 0;
    DWORD i;
    DWORD first = TlsAlloc();
    line("slot.direct", first < 64);
    slot_of("slot", first);
    while (used < ALL && high == OUT_OF_INDEXES) {
        DWORD got = TlsAlloc();
        if (got == OUT_OF_INDEXES) {
            break;
        }
        taken[used++] = got;
        if (got >= 64) {
            high = got;
        }
    }
    line("high.found", high != OUT_OF_INDEXES);
    slot_of("high", high);
    for (i = 0; i < used; i++) {
        TlsFree(taken[i]);
    }
    line("slot.free", (DWORD)TlsFree(first));
    SetLastError(MARK);
    line("slot.free.again", (DWORD)TlsFree(first));
    line("slot.free.error", GetLastError());
    line("slot.reuse", TlsAlloc() == first);
    line_wide("slot.reuse.value", (QWORD)TlsGetValue(first));
}

/* 入口に着いたときの RCX、RDX、RSP。 */
__attribute__((used)) static QWORD arrived[3];
__attribute__((used)) static DWORD thread_mxcsr;
__attribute__((used)) static unsigned short thread_control;
static DWORD thread_id;

__attribute__((used)) static DWORD WINAPI look(LPVOID parameter) {
    DWORD marker = 0;
    DWORD first = own;
    own++;
    line("thread.parameter", parameter == &section && arrived[0] == (QWORD)parameter);
    line("thread.rsp", (DWORD)arrived[2] & 15u);
    line("thread.control", thread_control);
    line("thread.mxcsr", thread_mxcsr);
    line("thread.self", *(const QWORD *)(teb(0x30) + 0x30) == teb(0x30));
    line("thread.stack", teb(0x08) > (QWORD)&marker && teb(0x10) < (QWORD)&marker);
    line("thread.id", GetCurrentThreadId() == thread_id && teb(0x48) == thread_id);
    line("thread.process", GetCurrentProcessId() == teb(0x40));
    line("thread.error", GetLastError());
    line("thread.tls", first << 16 | own);
    ExitThread(0x5Au);
}

__attribute__((naked)) static DWORD WINAPI look_first(LPVOID parameter) {
    __asm__("movq %rcx, arrived(%rip)\n\t"
            "movq %rdx, arrived+8(%rip)\n\t"
            "movq %rsp, arrived+16(%rip)\n\t"
            "fnstcw thread_control(%rip)\n\t"
            "stmxcsr thread_mxcsr(%rip)\n\t"
            "jmp look");
}

static DWORD WINAPI quick(LPVOID parameter) {
    return (DWORD)(QWORD)parameter;
}

static void threads(void) {
    HANDLE thread;
    HANDLE copy = NULL;
    HANDLE event = CreateEventA(NULL, TRUE, TRUE, NULL);
    DWORD code = 0;
    DWORD i;
    DWORD sum = 0;
    DWORD resumed;
    own = 0x77u;
    SetLastError(MARK);
    thread = CreateThread(NULL, 0x20000, look_first, &section, SUSPENDED, &thread_id);
    line("suspended", WaitForSingleObject(thread, 50));
    line("suspended.code", (DWORD)GetExitCodeThread(thread, &code) << 16 | code);
    line("suspend", SuspendThread(thread));
    /* 動き出したスレッドが書き終えるまで、こちらは書かない。 */
    resumed = ResumeThread(thread) << 8;
    resumed |= ResumeThread(thread);
    finish("thread", thread);
    line("resumed", resumed);
    line("own", own);
    /* 終わったスレッドの領域は戻り、続けて何度でも作れる。 */
    for (i = 0; i < 300; i++) {
        thread = start(quick, (LPVOID)(QWORD)i);
        WaitForSingleObjectEx(thread, INFINITE, FALSE);
        GetExitCodeThread(thread, &code);
        CloseHandle(thread);
        sum += code;
    }
    line("many", sum);
    line_wide("current.thread", (QWORD)GetCurrentThread());
    line_wide("current.process", (QWORD)GetCurrentProcess());
    line("duplicate", (DWORD)DuplicateHandle(GetCurrentProcess(), GetCurrentThread(), GetCurrentProcess(), &copy, 0, FALSE, 2));
    line("duplicate.real", copy != NULL && copy != GetCurrentThread());
    line("duplicate.close", (DWORD)CloseHandle(copy));
    line("event.set", WaitForSingleObject(event, 0));
    line("event.reset", (DWORD)ResetEvent(event));
    line("event.unset", WaitForSingleObject(event, 0));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    heaps();
    sections();
    locks();
    once();
    slots();
    threads();
    put("x64locks: done\r\n");
    ExitProcess(42);
}
