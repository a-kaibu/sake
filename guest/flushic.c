/*
 * 命令のキャッシュを捨てる関数の縦断シナリオ (kernel32 の FlushInstructionCache)。自分で命令を書き換える体験版が呼ぶ。
 *
 * プロセスのハンドル (今のプロセスの擬似ハンドル、NULL、でたらめな値) と範囲 (NULL と 0、自分の命令、
 * 割り当てていない番地、大きな長さ) の組ごとに戻り値と最後のエラーを書く。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT BOOL WINAPI FlushInstructionCache(HANDLE process, const void *base, DWORD size);
IMPORT HANDLE WINAPI GetCurrentProcess(void);

#define MARK 1234u

static void ask(const char *label, HANDLE process, const void *base, DWORD size) {
    BOOL got;
    DWORD error;
    SetLastError(MARK);
    got = FlushInstructionCache(process, base, size);
    error = GetLastError();
    put("flush.");
    put(label);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    HANDLE self = GetCurrentProcess();
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("flushic: start\r\n");
    ask("self_null", self, NULL, 0);
    ask("self_null_size", self, NULL, 4096);
    ask("self_code", self, (const void *)ask, 64);
    ask("self_unmapped", self, (const void *)0x00010000u, 4096);
    ask("self_kernel", self, (const void *)0x80000000u, 4096);
    ask("self_huge", self, (const void *)ask, 0xFFFFFFFFu);
    ask("null_handle", NULL, (const void *)ask, 64);
    ask("bogus_handle", (HANDLE)0x00001234u, (const void *)ask, 64);
    ask("thread_pseudo", (HANDLE)0xFFFFFFFEu, (const void *)ask, 64);
    put("flushic: end\r\n");
    ExitProcess(42);
}
