/*
 * スレッドごとの記憶域 (TLS) の縦断シナリオ: 実行ファイルの TLS のディレクトリ (__declspec(thread) の
 * 変数と TLS の関数の表) を、ローダがどう扱うかを書く。
 *
 * - プロセスの初め: 入口の前に、最初のスレッドで関数が DLL_PROCESS_ATTACH (1) で呼ばれる。引数は
 *   イメージの基底。変数は初めの内容 (と 0 の埋め草) を持つ。
 * - 新しいスレッド: 開始関数の前に、そのスレッドで DLL_THREAD_ATTACH (2) で呼ばれる。変数は
 *   他のスレッドの書き込みに関わらず初めの内容から始まる。開始関数から戻ると DLL_THREAD_DETACH (3)。
 * - ExitThread: 他にスレッドがあれば、呼んだスレッドで DLL_THREAD_DETACH (3) で呼ばれてから終わる。
 * - ExitProcess: 呼んだスレッドで DLL_PROCESS_DETACH (0) で呼ばれる。他のスレッドは先に終わっていて、
 *   クリティカルセクションを待ったまま終わったスレッドがあっても、関数はそのセクションを抜けて消せる。
 *
 * Windows のローダは自分の作業のスレッドでも DLL_THREAD_ATTACH で呼ぶことがあるので、関数は
 * このゲストが作ったスレッド (変数 role で見分ける) の分だけを覚え、最初のスレッドが待った後に書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef void(WINAPI *TLS_CALLBACK)(LPVOID, DWORD, LPVOID);

/* TLS のディレクトリ (IMAGE_TLS_DIRECTORY32)。C の実行時ライブラリが無いので自分で置く。 */
typedef struct {
    DWORD start;
    DWORD end;
    DWORD index;
    DWORD callbacks;
    DWORD zero_fill;
    DWORD characteristics;
} TLS_DIRECTORY;

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void WINAPI ExitThread(DWORD code);

typedef struct {
    DWORD debug_info;
    DWORD lock_count;
    DWORD recursion_count;
    DWORD owning_thread;
    DWORD lock_semaphore;
    DWORD spin_count;
} CRITICAL_SECTION;

IMPORT void WINAPI InitializeCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI DeleteCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *cs);
IMPORT void WINAPI LeaveCriticalSection(CRITICAL_SECTION *cs);

DWORD _tls_index = 0;
/* 変数へのアクセスが使う、スレッド環境の中の TLS の指し先の表の位置 (FS:[0x2C])。 */
__asm__(".globl __tls_array\n.set __tls_array, 44");
__attribute__((section(".tls"))) char _tls_start = 0;
__attribute__((section(".tls$ZZZ"))) char _tls_end = 0;

/* 初めの内容のある変数と、0 で始まる変数。 */
static __declspec(thread) DWORD counter = 0x1234u;
static __declspec(thread) DWORD seen_reason = 0xFFFFFFFFu;
static __declspec(thread) DWORD role;

#define ROLE_WORKER 0x77u
#define ROLE_EXITER 0x78u

/* 関数が覚えたこと (最初のスレッドが書く)。 */
static DWORD process_attach_reason = 0xFFFFFFFFu;
static DWORD process_attach_counter;
static DWORD process_attach_base_ok;
static DWORD calls_before_entry;
static DWORD worker_detach_reason = 0xFFFFFFFFu;
static DWORD worker_detach_counter;
static DWORD worker_detach_base_ok;
static DWORD exiter_detach_reason = 0xFFFFFFFFu;
static DWORD exiter_detach_counter;
static DWORD entered;
/* 最初のスレッドが持ち、もう一つのスレッドが待ったまま ExitProcess を迎えるセクション。 */
static CRITICAL_SECTION section;
static HANDLE section_started;
static DWORD section_after;

static void WINAPI callback(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)reserved;
    DWORD base_ok = base == (LPVOID)GetModuleHandleA(NULL);
    if (reason == 1) {
        process_attach_reason = reason;
        process_attach_counter = counter;
        process_attach_base_ok = base_ok;
        calls_before_entry += entered ? 0u : 1u;
        counter = counter + 1u;
        seen_reason = reason;
    } else if (reason == 2) {
        seen_reason = reason;
    } else if (reason == 3 && role == ROLE_WORKER) {
        worker_detach_reason = reason;
        worker_detach_counter = counter;
        worker_detach_base_ok = base_ok;
    } else if (reason == 3 && role == ROLE_EXITER) {
        exiter_detach_reason = reason;
        exiter_detach_counter = counter;
    } else if (reason == 0) {
        out = GetStdHandle(STD_OUTPUT_HANDLE);
        line("process.detach.reason", reason);
        line("process.detach.counter", counter);
        line("process.detach.base", base_ok);
        line("process.detach.section.lock_count", section.lock_count);
        LeaveCriticalSection(&section);
        DeleteCriticalSection(&section);
        line("process.detach.section.deleted", section.lock_count);
        line("process.detach.section.after", section_after);
    }
}

__attribute__((section(".CRT$XLA"))) TLS_CALLBACK __xl_a = 0;
__attribute__((section(".CRT$XLB"))) TLS_CALLBACK tls_callback = callback;
__attribute__((section(".CRT$XLZ"))) TLS_CALLBACK __xl_z = 0;

const TLS_DIRECTORY _tls_used = {
    (DWORD)&_tls_start, (DWORD)&_tls_end, (DWORD)&_tls_index, (DWORD)(&__xl_a + 1), 0, 0,
};

/* 新しいスレッドが見た変数 (開始関数の初め)。 */
static DWORD worker_counter;
static DWORD worker_seen_reason;

static DWORD WINAPI worker(LPVOID parameter) {
    (void)parameter;
    role = ROLE_WORKER;
    worker_counter = counter;
    worker_seen_reason = seen_reason;
    counter = 0x5678u;
    return 7;
}

/* ExitThread で終わるスレッド (後ろは動かない)。 */
static DWORD exiter_after;

static DWORD WINAPI exiter(LPVOID parameter) {
    (void)parameter;
    role = ROLE_EXITER;
    counter = 0x9ABCu;
    ExitThread(9);
    exiter_after = 1;
    return 8;
}

/* 最初のスレッドが持つセクションへ入ろうとして、待ったまま ExitProcess で終わるスレッド。 */
static DWORD WINAPI sectioner(LPVOID parameter) {
    (void)parameter;
    SetEvent(section_started);
    EnterCriticalSection(&section);
    section_after = 1;
    LeaveCriticalSection(&section);
    return 6;
}

void entry(void) {
    HANDLE thread;
    DWORD code = 0;
    entered = 1;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tls: start\r\n");
    line("tls.index", _tls_index);
    line("process.attach.reason", process_attach_reason);
    line("process.attach.counter", process_attach_counter);
    line("process.attach.base", process_attach_base_ok);
    line("process.attach.before_entry", calls_before_entry);
    line("main.counter", counter);
    line("main.seen_reason", seen_reason);
    line("main.role", role);

    thread = CreateThread(NULL, 0, worker, NULL, 0, NULL);
    line("thread.ok", thread != NULL);
    line("wait.thread", WaitForSingleObject(thread, INFINITE));
    line("thread.code.ok", (DWORD)GetExitCodeThread(thread, &code));
    line("thread.code", code);
    line("worker.counter", worker_counter);
    line("worker.seen_reason", worker_seen_reason);
    line("worker.detach.reason", worker_detach_reason);
    line("worker.detach.counter", worker_detach_counter);
    line("worker.detach.base", worker_detach_base_ok);
    line("main.counter.after", counter);
    line("close.thread", (DWORD)CloseHandle(thread));

    thread = CreateThread(NULL, 0, exiter, NULL, 0, NULL);
    line("exiter.ok", thread != NULL);
    line("wait.exiter", WaitForSingleObject(thread, INFINITE));
    line("exiter.code.ok", (DWORD)GetExitCodeThread(thread, &code));
    line("exiter.code", code);
    line("exiter.after", exiter_after);
    line("exiter.detach.reason", exiter_detach_reason);
    line("exiter.detach.counter", exiter_detach_counter);
    line("close.exiter", (DWORD)CloseHandle(thread));

    InitializeCriticalSection(&section);
    EnterCriticalSection(&section);
    section_started = CreateEventA(NULL, 0, 0, NULL);
    thread = CreateThread(NULL, 0, sectioner, NULL, 0, NULL);
    line("sectioner.ok", thread != NULL);
    line("wait.sectioner.started", WaitForSingleObject(section_started, INFINITE));
    line("wait.sectioner.blocked", WaitForSingleObject(thread, 200));
    line("sectioner.lock_count", section.lock_count);
    put("tls: exit\r\n");
    ExitProcess(42);
}
