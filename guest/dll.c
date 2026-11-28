/*
 * DLL の縦断シナリオ: 実行ファイルと同じ所の DLL (dllbase.dll と、それを import する dllmod.dll) を
 * import して、ローダが次のとおりに扱うことを書く。
 *
 * - 依存の先 (dllbase) から初期化の関数 (DllMain) を DLL_PROCESS_ATTACH で呼び、実行ファイルの TLS の
 *   関数はその後、入口はさらにその後。静的な読み込みでは三つ目の引数は NULL でない。
 * - 関数・データ・序数だけの export・別の DLL と kernel32 への転送が結べ、同じ基底を望む二つの DLL の
 *   一方は再配置されて、絶対アドレスの表も直っている。
 * - 新しいスレッドの初めと終わりに、各 DLL と TLS の関数が DLL_THREAD_ATTACH・DETACH で呼ばれる順。
 * - ExitProcess で DLL_PROCESS_DETACH が呼ばれる順 (各 DLL がその場で書く)。
 *
 * Windows のローダは自分の作業のスレッドでも DLL_THREAD_ATTACH で呼ぶことがあるので、記録は最初の
 * スレッドとこのゲストが作ったスレッドの分だけを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef void(WINAPI *TLS_CALLBACK)(LPVOID, DWORD, LPVOID);

typedef struct {
    DWORD start;
    DWORD end;
    DWORD index;
    DWORD callbacks;
    DWORD zero_fill;
    DWORD characteristics;
} TLS_DIRECTORY;

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void note(DWORD who, DWORD reason);
IMPORT DWORD log_count(void);
IMPORT DWORD log_entry(DWORD i, DWORD *thread);
IMPORT DWORD base_reserved(void);
IMPORT LPVOID base_handle(void);
IMPORT DWORD dll_value;
IMPORT DWORD call_table(DWORD x);
IMPORT DWORD mod_seen(void);
IMPORT DWORD forwarded_thread_id(void);
IMPORT DWORD forwarded_count(void);
/* dllmod.dll の序数 7 (名前の無い export)。 */
IMPORT DWORD by_ordinal(void);

DWORD _tls_index = 0;
__asm__(".globl __tls_array\n.set __tls_array, 44");
__attribute__((section(".tls"))) char _tls_start = 0;
__attribute__((section(".tls$ZZZ"))) char _tls_end = 0;
static __declspec(thread) DWORD tls_dummy = 1;

static void WINAPI callback(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    (void)reserved;
    if (reason == 0) {
        out = GetStdHandle(STD_OUTPUT_HANDLE);
        line("detach.tls", reason);
    } else {
        note('T', reason + tls_dummy - 1u);
    }
}

__attribute__((section(".CRT$XLA"))) TLS_CALLBACK __xl_a = 0;
__attribute__((section(".CRT$XLB"))) TLS_CALLBACK tls_callback = callback;
__attribute__((section(".CRT$XLZ"))) TLS_CALLBACK __xl_z = 0;

const TLS_DIRECTORY _tls_used = {
    (DWORD)&_tls_start, (DWORD)&_tls_end, (DWORD)&_tls_index, (DWORD)(&__xl_a + 1), 0, 0,
};

static DWORD worker_id;

static DWORD WINAPI worker(LPVOID parameter) {
    (void)parameter;
    note('W', 0x99u);
    return 3;
}

/* 記録のうち、最初のスレッドとこのゲストが作ったスレッドの分を書く。 */
static void show_log(DWORD main_id) {
    DWORD i;
    DWORD shown = 0;
    for (i = 0; i < log_count(); i++) {
        DWORD thread = 0;
        DWORD entry = log_entry(i, &thread);
        if (thread == main_id || (worker_id != 0 && thread == worker_id)) {
            put("log.");
            put_hex(shown);
            put(thread == main_id ? ".main" : ".worker");
            line("", entry);
            shown++;
        }
    }
}

void entry(void) {
    HANDLE thread;
    DWORD id = 0;
    DWORD code = 0;
    DWORD main_id = GetCurrentThreadId();
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dll: start\r\n");
    show_log(main_id);
    line("attach.reserved", base_reserved());
    line("attach.base_is_module", base_handle() != NULL && base_handle() != (LPVOID)GetModuleHandleA(NULL));
    line("mod.seen_base", mod_seen() >= 1u);
    line("data", dll_value);
    line("table", call_table(5));
    line("ordinal", by_ordinal());
    line("forward.kernel32", forwarded_thread_id() == main_id);
    line("forward.dll", forwarded_count() == log_count());

    thread = CreateThread(NULL, 0, worker, NULL, 0, &id);
    worker_id = id;
    line("wait.thread", WaitForSingleObject(thread, INFINITE));
    GetExitCodeThread(thread, &code);
    line("thread.code", code);
    CloseHandle(thread);
    put("after.thread\r\n");
    show_log(main_id);
    put("dll: exit\r\n");
    ExitProcess(42);
}
