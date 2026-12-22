/*
 * 実行ファイルの入口から戻ることを問うゲスト。他のスレッドが動いている間、入口から戻った最初のスレッドだけが
 * 終わり (TLS の関数は DLL_THREAD_DETACH、持っていた mutex は捨てられる)、プロセスは続く。プロセスは最後の
 * スレッドが開始関数から戻ったときに、その値で終わる (TLS の関数は DLL_PROCESS_DETACH)。
 *
 * 最初のスレッドが終わり切ったことは、それが持っていた mutex の待ちが WAIT_ABANDONED (0x80) で解けることで知る。
 * Windows のローダは自分の作業のスレッドでも TLS の関数を呼ぶことがあるので、最初のスレッドの分だけを覚える。
 */
#include "out.h"

typedef void (WINAPI *TLS_CALLBACK)(LPVOID base, DWORD reason, LPVOID reserved);

typedef struct {
    DWORD start;
    DWORD end;
    DWORD index;
    DWORD callbacks;
    DWORD zero_fill;
    DWORD characteristics;
} TLS_DIRECTORY;

IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owned, LPCSTR name);

DWORD _tls_index = 0;
__asm__(".globl __tls_array\n.set __tls_array, 44");
__attribute__((section(".tls"))) char _tls_start = 0;
__attribute__((section(".tls$ZZZ"))) char _tls_end = 0;

static DWORD main_thread;
static DWORD main_reason = 0xFFFFFFFFu;
static HANDLE held;

static void WINAPI tls_callback_fn(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    (void)reserved;
    if (reason == 3 && GetCurrentThreadId() == main_thread) {
        main_reason = reason;
    } else if (reason == 0) {
        line("process.detach.on_main", (DWORD)(GetCurrentThreadId() == main_thread));
    }
}

__attribute__((section(".CRT$XLA"))) TLS_CALLBACK __xl_a = 0;
__attribute__((section(".CRT$XLB"))) TLS_CALLBACK tls_callback = tls_callback_fn;
__attribute__((section(".CRT$XLZ"))) TLS_CALLBACK __xl_z = 0;

const TLS_DIRECTORY _tls_used = {
    (DWORD)&_tls_start, (DWORD)&_tls_end, (DWORD)&_tls_index, (DWORD)(&__xl_a + 1), 0, 0,
};

static DWORD WINAPI outlives(LPVOID parameter) {
    (void)parameter;
    line("main.mutex", WaitForSingleObject(held, 0xFFFFFFFFu));
    line("main.detach", main_reason);
    put("entryret: worker returns\r\n");
    return 42;
}

/* 入口の中身。戻り値は最初のスレッドの終了コードで、プロセスの終了コードにはならない。 */
DWORD body(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    main_thread = GetCurrentThreadId();
    held = CreateMutexA(NULL, TRUE, NULL);
    put("entryret: main returns\r\n");
    CreateThread(NULL, 0, outlives, NULL, 0, NULL);
    return 7;
}

/* win.h の入口は戻れない型なので、戻る入口は機械語で書く。 */
__declspec(naked) void entry(void) {
    __asm__("call _body\n\tret");
}
