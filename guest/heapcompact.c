/*
 * HeapCompact の縦断シナリオ: プロセスのヒープと、作ったヒープ (伸びるもの・伸びないもの) で、空いた範囲の一番長い
 * もののバイト数が 0 でないこと、最後のエラーを変えないこと、旗で答えが変わらないこと、使っているブロックの番地も
 * 中身も変えないことを見る。
 *
 * 長さはヒープの見出しと区画の並びで決まり、プロセスのヒープでは実行のたびに変わる。なので書くのは 0 でないかだけで、
 * 数をそのまま書くのは、まだ何も確保していない伸びないヒープ (確定していない残り 0xF000) だけ。
 * 各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned char BYTE;

IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT HANDLE WINAPI HeapCreate(DWORD options, SIZE_T initial, SIZE_T maximum);
IMPORT BOOL WINAPI HeapDestroy(HANDLE heap);
IMPORT LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, SIZE_T size);
IMPORT BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, LPVOID block);
IMPORT SIZE_T WINAPI HeapCompact(HANDLE heap, DWORD flags);

#define MARK 1234u
#define COUNT 40

static DWORD some(const char *name, HANDLE heap, DWORD flags) {
    DWORD longest;
    DWORD error;
    SetLastError(MARK);
    longest = HeapCompact(heap, flags);
    error = GetLastError();
    put(name);
    put(" some=");
    put_hex(longest != 0);
    put(" error=");
    put_hex(error);
    put("\r\n");
    return longest;
}

static void made(const char *name, DWORD options, SIZE_T initial, SIZE_T maximum) {
    static const DWORD FLAGS[] = {1, 2, 4, 8, 0x10, 0x40000, 0x80000000u};
    static const char *const NAMES[] = {"flags.1", "flags.2", "flags.4", "flags.8", "flags.10", "flags.40000", "flags.80000000"};
    HANDLE heap = HeapCreate(options, initial, maximum);
    BYTE *blocks[COUNT];
    DWORD before;
    DWORD kept = 1;
    int i;
    put(name);
    put("\r\n");
    before = some("fresh", heap, 0);
    line("again.same", some("again", heap, 0) == before);
    for (i = 0; i < COUNT; i++) {
        blocks[i] = HeapAlloc(heap, 0, 1000);
        blocks[i][0] = (BYTE)i;
        blocks[i][999] = (BYTE)~i;
    }
    some("forty", heap, 0);
    for (i = 0; i < COUNT; i += 2) {
        HeapFree(heap, 0, blocks[i]);
    }
    before = some("half", heap, 0);
    for (i = 0; i < 7; i++) {
        line("  same", some(NAMES[i], heap, FLAGS[i]) == before);
    }
    for (i = 1; i < COUNT; i += 2) {
        kept &= blocks[i][0] == (BYTE)i && blocks[i][999] == (BYTE)~i;
        kept &= HeapFree(heap, 0, blocks[i]) != 0;
    }
    line("kept", kept);
    some("empty", heap, 0);
    line("destroy", (DWORD)HeapDestroy(heap));
}

void entry(void) {
    HANDLE fixed;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HeapFree(GetProcessHeap(), 0, HeapAlloc(GetProcessHeap(), 0, 5000));
    some("process", GetProcessHeap(), 0);
    some("process.noserialize", GetProcessHeap(), 1);
    made("growable", 0, 0x1000, 0);
    made("growable.noserialize", 1, 0x1000, 0);
    made("growable.default", 0, 0, 0);
    made("fixed", 0, 0x1000, 0x10000);
    made("fixed.committed", 0, 0x10000, 0x10000);
    fixed = HeapCreate(0, 0x1000, 0x10000);
    line("fixed.length", HeapCompact(fixed, 0));
    HeapDestroy(fixed);
    put("heapcompact: end\r\n");
    ExitProcess(42);
}
