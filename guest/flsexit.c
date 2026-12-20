/*
 * スレッドとプロセスの終わりに、FLS の後始末の関数と TLS の関数 (DLL_THREAD_DETACH・DLL_PROCESS_DETACH)
 * がどの順で呼ばれるかを問うゲスト。後に取った番号から先に値を置き、番号の順か置いた順かも分ける。
 * 起きたことは呼ばれた順に記録し (スレッドの終わり)、プロセスの終わりはその場で書く。
 */
#include "out.h"

typedef void (WINAPI *FLS_CALLBACK)(void *value);
typedef void (WINAPI *TLS_CALLBACK)(LPVOID base, DWORD reason, LPVOID reserved);

typedef struct {
    DWORD start;
    DWORD end;
    DWORD index;
    DWORD callbacks;
    DWORD zero_fill;
    DWORD characteristics;
} TLS_DIRECTORY;

IMPORT DWORD WINAPI FlsAlloc(FLS_CALLBACK callback);
IMPORT BOOL WINAPI FlsSetValue(DWORD index, void *value);
IMPORT HANDLE WINAPI CreateThread(void *attributes, DWORD stack, DWORD (WINAPI *start)(void *), void *parameter, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT void WINAPI ExitThread(DWORD code);

DWORD _tls_index = 0;
__asm__(".globl __tls_array\n.set __tls_array, 44");
__attribute__((section(".tls"))) char _tls_start = 0;
__attribute__((section(".tls$ZZZ"))) char _tls_end = 0;

static BOOL exiting;
static char events[512];
static DWORD used;

static void note(const char *text) {
    DWORD i;
    if (exiting) {
        put(text);
        put("\r\n");
        return;
    }
    for (i = 0; text[i] != 0 && used + 2 < sizeof events; i++) {
        events[used++] = text[i];
    }
    events[used++] = ' ';
}

static void flush(const char *name) {
    events[used] = 0;
    put(name);
    put(": ");
    put(events);
    put("\r\n");
    used = 0;
}

static void WINAPI tls_callback_fn(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    (void)reserved;
    if (reason == 3) {
        note("tls.thread_detach");
    } else if (reason == 0) {
        note("tls.process_detach");
    } else if (reason == 2) {
        note("tls.thread_attach");
    }
}

__attribute__((section(".CRT$XLA"))) TLS_CALLBACK __xl_a = 0;
__attribute__((section(".CRT$XLB"))) TLS_CALLBACK tls_callback = tls_callback_fn;
__attribute__((section(".CRT$XLZ"))) TLS_CALLBACK __xl_z = 0;

const TLS_DIRECTORY _tls_used = {
    (DWORD)&_tls_start, (DWORD)&_tls_end, (DWORD)&_tls_index, (DWORD)(&__xl_a + 1), 0, 0,
};

static void WINAPI first_cleanup(void *value) {
    note((DWORD)value == 0x11u ? "fls.first(0x11)" : "fls.first(other)");
}

static void WINAPI second_cleanup(void *value) {
    note((DWORD)value == 0x22u ? "fls.second(0x22)" : "fls.second(other)");
}

static DWORD first, second, plain;

static DWORD WINAPI returns(void *parameter) {
    (void)parameter;
    FlsSetValue(second, (void *)0x22u);
    FlsSetValue(plain, (void *)0x33u);
    FlsSetValue(first, (void *)0x11u);
    note("worker.return");
    return 1;
}

static DWORD WINAPI exits(void *parameter) {
    (void)parameter;
    FlsSetValue(first, (void *)0x11u);
    FlsSetValue(second, (void *)0x22u);
    note("worker.exit_thread");
    ExitThread(2);
    return 3;
}

static void run(DWORD (WINAPI *start)(void *), const char *name) {
    HANDLE thread = CreateThread(NULL, 0, start, NULL, 0, NULL);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    flush(name);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("flsexit: start\r\n");
    first = FlsAlloc(first_cleanup);
    second = FlsAlloc(second_cleanup);
    plain = FlsAlloc(NULL);
    flush("start");
    run(returns, "returns");
    run(exits, "exits");
    FlsSetValue(second, (void *)0x22u);
    FlsSetValue(first, (void *)0x11u);
    exiting = TRUE;
    put("flsexit: exit\r\n");
    ExitProcess(42);
}
