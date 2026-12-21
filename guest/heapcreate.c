/*
 * 作ったヒープの縦断シナリオ (kernel32 の HeapCreate・HeapDestroy と、作ったヒープへの HeapAlloc・
 * HeapReAlloc・HeapSize・HeapFree)。MSVC の C 実行時ライブラリは起動で HeapCreate(0 か 1, 0x1000, 0) を
 * 呼び、そのヒープへ確保する。
 *
 * - HeapCreate の値が 0 でなく、プロセスのヒープと違い、64 KiB の境か。最後のエラー。
 * - 作ったヒープへの確保の揃え・HeapSize・中身・伸縮・解放と、二つのヒープのブロックが混ざらないこと。
 * - 最大の大きさを決めたヒープ (伸びないヒープ) で、最大を超える確保が NULL か、そのときの最後のエラー。
 *   最大の大きさが初めの大きさより小さい HeapCreate。HEAP_NO_SERIALIZE の HeapCreate。
 * - HeapDestroy の値と最後のエラー。
 *
 * 各行の前に最後のエラーを 1234 にする。アドレスの数値は書かない。同じ実行ファイルを Windows 実機と
 * sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned char BYTE;

IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT HANDLE WINAPI HeapCreate(DWORD options, SIZE_T initial, SIZE_T maximum);
IMPORT BOOL WINAPI HeapDestroy(HANDLE heap);
IMPORT LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, SIZE_T size);
IMPORT LPVOID WINAPI HeapReAlloc(HANDLE heap, DWORD flags, LPVOID block, SIZE_T size);
IMPORT BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, LPVOID block);
IMPORT SIZE_T WINAPI HeapSize(HANDLE heap, DWORD flags, const void *block);

#define HEAP_NO_SERIALIZE 0x01u
#define HEAP_ZERO_MEMORY 0x08u
#define MARK 1234u

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void fill(BYTE *p, DWORD size, DWORD seed) {
    DWORD i;
    for (i = 0; i < size; i++) {
        p[i] = (BYTE)(seed * 31u + i);
    }
}

static DWORD same(const BYTE *p, DWORD size, DWORD seed) {
    DWORD i;
    for (i = 0; i < size; i++) {
        if (p[i] != (BYTE)(seed * 31u + i)) {
            return 0;
        }
    }
    return 1;
}

static DWORD zero(const BYTE *p, DWORD size) {
    DWORD i;
    for (i = 0; i < size; i++) {
        if (p[i] != 0) {
            return 0;
        }
    }
    return 1;
}

void entry(void) {
    HANDLE heap;
    HANDLE other;
    HANDLE fixed;
    HANDLE raising;
    BYTE *a;
    BYTE *b;
    BYTE *c;
    BYTE *big;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("heapcreate: start\r\n");

    SetLastError(MARK);
    heap = HeapCreate(0, 0x1000, 0);
    result("create.nonzero", heap != NULL);
    line("create.process", heap == GetProcessHeap());
    line("create.low", (DWORD)heap & 0xFFFFu);

    SetLastError(MARK);
    a = (BYTE *)HeapAlloc(heap, 0, 10);
    result("alloc.nonzero", a != NULL);
    line("alloc.align", (DWORD)a & 7u);
    SetLastError(MARK);
    result("alloc.size", (DWORD)HeapSize(heap, 0, a));
    fill(a, 10, 1);
    SetLastError(MARK);
    b = (BYTE *)HeapAlloc(heap, HEAP_ZERO_MEMORY, 100);
    result("zero.nonzero", b != NULL);
    line("zero.zero", zero(b, 100));
    fill(b, 100, 2);
    SetLastError(MARK);
    a = (BYTE *)HeapReAlloc(heap, 0, a, 5000);
    result("grow.nonzero", a != NULL);
    line("grow.kept", same(a, 10, 1));
    line("grow.other", same(b, 100, 2));
    SetLastError(MARK);
    result("grow.size", (DWORD)HeapSize(heap, 0, a));

    SetLastError(MARK);
    other = HeapCreate(HEAP_NO_SERIALIZE, 0, 0);
    result("other.nonzero", other != NULL);
    line("other.same", other == heap);
    line("other.low", (DWORD)other & 0xFFFFu);
    c = (BYTE *)HeapAlloc(other, 0, 64);
    fill(c, 64, 3);
    for (i = 0; i < 200; i++) {
        BYTE *p = (BYTE *)HeapAlloc(other, 0, 16 + i);
        fill(p, 16 + i, 100 + i);
        if (!same(p, 16 + i, 100 + i)) {
            line("other.mixed", i);
        }
    }
    line("other.kept", same(c, 64, 3) && same(a, 10, 1) && same(b, 100, 2));

    SetLastError(MARK);
    fixed = HeapCreate(0, 0x1000, 0x10000);
    result("fixed.nonzero", fixed != NULL);
    SetLastError(MARK);
    big = (BYTE *)HeapAlloc(fixed, 0, 0x20000);
    result("fixed.over", big != NULL);
    SetLastError(MARK);
    big = (BYTE *)HeapAlloc(fixed, 0, 0x8000);
    result("fixed.inside", big != NULL);
    SetLastError(MARK);
    result("fixed.destroy", (DWORD)HeapDestroy(fixed));

    SetLastError(MARK);
    fixed = HeapCreate(0, 0x10000, 0x1000);
    result("smallmax.nonzero", fixed != NULL);
    if (fixed != NULL) {
        SetLastError(MARK);
        result("smallmax.destroy", (DWORD)HeapDestroy(fixed));
    }

    SetLastError(MARK);
    raising = HeapCreate(4, 0, 0);
    result("raises.nonzero", raising != NULL);
    SetLastError(MARK);
    c = (BYTE *)HeapAlloc(raising, 0, 64);
    result("raises.alloc", c != NULL);
    fill(c, 64, 7);
    SetLastError(MARK);
    c = (BYTE *)HeapReAlloc(raising, 0, c, 4096);
    result("raises.realloc", c != NULL && same(c, 64, 7));
    SetLastError(MARK);
    result("raises.free", (DWORD)HeapFree(raising, 0, c));
    SetLastError(MARK);
    result("raises.destroy", (DWORD)HeapDestroy(raising));

    SetLastError(MARK);
    result("free", (DWORD)HeapFree(heap, 0, b));
    SetLastError(MARK);
    result("destroy.other", (DWORD)HeapDestroy(other));
    SetLastError(MARK);
    result("destroy", (DWORD)HeapDestroy(heap));
    put("heapcreate: exit\r\n");
    ExitProcess(42);
}
