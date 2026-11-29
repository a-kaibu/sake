/*
 * プロセスのヒープの縦断シナリオ: FreeType の Windows の ftsystem.c が使う順に、GetProcessHeap の
 * ヒープへ HeapAlloc・HeapReAlloc・HeapFree を頼む。
 *
 * - GetProcessHeap が毎回同じか。8 バイトの境か、HEAP_ZERO_MEMORY の中身が 0 か、大きさ 0 の確保。
 * - 伸ばした (その場と、離れた先への) HeapReAlloc が前の中身を保つか、縮めた HeapReAlloc の先頭。
 * - 確保できない大きさ、NULL の HeapFree。
 * - 大きさの違う 600 個のブロックを確保・解放・伸縮して、中身が混ざらないか。
 *
 * アドレスの数値は書かない。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned char BYTE;

IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, SIZE_T size);
IMPORT LPVOID WINAPI HeapReAlloc(HANDLE heap, DWORD flags, LPVOID block, SIZE_T size);
IMPORT BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, LPVOID block);

#define HEAP_ZERO_MEMORY 0x08u
#define MARK 1234u
#define COUNT 600u

static BYTE *blocks[COUNT];
static DWORD sizes[COUNT];

static void fill(BYTE *p, DWORD size, DWORD seed) {
    DWORD i;
    for (i = 0; i < size; i++) {
        p[i] = (BYTE)(seed * 31u + i);
    }
}

static int same(const BYTE *p, DWORD size, DWORD seed) {
    DWORD i;
    for (i = 0; i < size; i++) {
        if (p[i] != (BYTE)(seed * 31u + i)) {
            return 0;
        }
    }
    return 1;
}

static int zero(const BYTE *p, DWORD size) {
    DWORD i;
    for (i = 0; i < size; i++) {
        if (p[i] != 0) {
            return 0;
        }
    }
    return 1;
}

static void many(HANDLE heap) {
    DWORD seed = 12345;
    DWORD i;
    int ok = 1;
    for (i = 0; i < COUNT; i++) {
        seed = seed * 1103515245u + 12345u;
        sizes[i] = 1 + (seed >> 16) % 3000;
        blocks[i] = (BYTE *)HeapAlloc(heap, 0, sizes[i]);
        if (blocks[i] == NULL || ((DWORD)blocks[i] & 7u) != 0) {
            ok = 0;
            break;
        }
        fill(blocks[i], sizes[i], i);
    }
    line("many.alloc", (DWORD)ok);
    for (i = 0; ok && i < COUNT; i += 2) {
        ok = HeapFree(heap, 0, blocks[i]) != 0;
        blocks[i] = NULL;
    }
    line("many.free", (DWORD)ok);
    for (i = 1; ok && i < COUNT; i += 2) {
        DWORD grown = sizes[i] * 2 + 7;
        BYTE *moved = (BYTE *)HeapReAlloc(heap, 0, blocks[i], grown);
        if (moved == NULL || !same(moved, sizes[i], i)) {
            ok = 0;
            break;
        }
        blocks[i] = moved;
        sizes[i] = grown;
        fill(blocks[i], sizes[i], i);
    }
    line("many.realloc", (DWORD)ok);
    for (i = 1; ok && i < COUNT; i += 2) {
        ok = same(blocks[i], sizes[i], i);
    }
    line("many.intact", (DWORD)ok);
    for (i = 1; i < COUNT; i += 2) {
        HeapFree(heap, 0, blocks[i]);
    }
}

void entry(void) {
    HANDLE heap;
    BYTE *small;
    BYTE *zeroed;
    BYTE *empty;
    BYTE *grown;
    BYTE *far;
    BYTE *blocker;
    BYTE *shrunk;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("heap: start\r\n");
    heap = GetProcessHeap();
    line("heap", heap != NULL);
    line("heap.same", heap == GetProcessHeap());
    SetLastError(MARK);
    small = (BYTE *)HeapAlloc(heap, 0, 1);
    line("small", small != NULL);
    line("small.align", (DWORD)small & 7u);
    line("small.error", GetLastError());
    zeroed = (BYTE *)HeapAlloc(heap, HEAP_ZERO_MEMORY, 1000);
    line("zeroed.align", (DWORD)zeroed & 7u);
    line("zeroed.zero", (DWORD)zero(zeroed, 1000));
    empty = (BYTE *)HeapAlloc(heap, 0, 0);
    line("empty", empty != NULL);
    line("empty.distinct", empty != small && empty != zeroed);

    grown = (BYTE *)HeapAlloc(heap, 0, 16);
    fill(grown, 16, 7);
    grown = (BYTE *)HeapReAlloc(heap, 0, grown, 40);
    line("grown.kept", (DWORD)same(grown, 16, 7));
    blocker = (BYTE *)HeapAlloc(heap, 0, 64);
    fill(grown, 40, 8);
    far = (BYTE *)HeapReAlloc(heap, 0, grown, 200000);
    line("far", far != NULL);
    line("far.kept", (DWORD)same(far, 40, 8));
    line("far.align", (DWORD)far & 7u);
    fill(far, 64, 9);
    shrunk = (BYTE *)HeapReAlloc(heap, 0, far, 8);
    line("shrunk.same", shrunk == far);
    line("shrunk.kept", (DWORD)same(shrunk, 8, 9));
    zeroed = (BYTE *)HeapReAlloc(heap, HEAP_ZERO_MEMORY, zeroed, 3000);
    line("zeroed.grown", (DWORD)zero(zeroed, 3000));

    SetLastError(MARK);
    line("huge", HeapAlloc(heap, 0, 0x7FFFFFF0u) != NULL);
    line("huge.error", GetLastError());
    SetLastError(MARK);
    line("free.null", (DWORD)HeapFree(heap, 0, NULL));
    line("free.null.error", GetLastError());
    SetLastError(MARK);
    line("free", (DWORD)HeapFree(heap, 0, small));
    line("free.error", GetLastError());
    HeapFree(heap, 0, zeroed);
    HeapFree(heap, 0, empty);
    HeapFree(heap, 0, blocker);
    HeapFree(heap, 0, shrunk);
    many(heap);
    put("heap: exit\r\n");
    ExitProcess(42);
}
