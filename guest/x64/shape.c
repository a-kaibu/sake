/*
 * x64 (PE32+) の実行ファイル: 名前と序数の import、スレッドごとの記憶域 (TLS)、資源、再配置の要る番地、関数の表 (.pdata) を持ち、
 * それぞれを使った値を標準出力へ書く。4 GiB より下に置く形 (/largeaddressaware:no) では、32 ビットの番地 (HIGHLOW の再配置) も使う。
 */
#include "../out.h"

IMPORT DWORD parts_value;
IMPORT DWORD parts_add(DWORD index, DWORD by);
IMPORT DWORD parts_split(DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f);
IMPORT DWORD parts_by_ordinal(void);
IMPORT DWORD parts_thread_id(void);

typedef void(WINAPI *TLS_CALLBACK)(LPVOID, DWORD, LPVOID);

/* TLS のディレクトリ (IMAGE_TLS_DIRECTORY64)。C の実行時ライブラリが無いので自分で置く。 */
typedef struct {
    void *start;
    void *end;
    DWORD *index;
    const TLS_CALLBACK *callbacks;
    DWORD zero_fill;
    DWORD characteristics;
} TLS_DIRECTORY;

DWORD _tls_index = 0;
__attribute__((section(".tls"))) char _tls_start = 0;
__attribute__((section(".tls$ZZZ"))) char _tls_end = 0;

static __declspec(thread) DWORD counter = 0x1234u;

static DWORD attached;

static void WINAPI on_thread(LPVOID module, DWORD reason, LPVOID reserved) {
    (void)module;
    (void)reserved;
    if (reason == 1) {
        attached++;
    }
}

static const TLS_CALLBACK callbacks[2] = {on_thread, NULL};

__attribute__((used)) const TLS_DIRECTORY _tls_used = {&_tls_start, &_tls_end, &_tls_index, callbacks, 0, 0};

#ifdef LOW
/* 番地を 32 ビットで持つ。4 GiB より下に置くイメージだけが使える。 */
__asm__(".section .rdata,\"dr\"\n.globl low_address\nlow_address:\n.long parts_word\n.text");
extern const DWORD low_address;
DWORD parts_word = 0x10adu;
#endif

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    counter++;
    line("tls", counter);
    line("attached", attached);
    line("value", parts_value);
    line("add", parts_add(2, 100));
    line("split", parts_split(0, 1, 2, 3, 2, 1));
    line("ordinal", parts_by_ordinal());
    line("thread", parts_thread_id() == GetCurrentThreadId());
#ifdef LOW
    line("low", *(const DWORD *)(unsigned long long)low_address);
#endif
    ExitProcess(42);
}
