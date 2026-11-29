/*
 * プロセスのヒープの縦断シナリオ: FreeType の Windows の ftsystem.c が使う順に、GetProcessHeap の
 * ヒープへ HeapAlloc・HeapReAlloc・HeapFree を頼む。
 *
 * - GetProcessHeap が毎回同じか。8 バイトの境か、HEAP_ZERO_MEMORY の中身が 0 か、大きさ 0 の確保。
 * - 伸ばした (その場と、離れた先への) HeapReAlloc が前の中身を保つか、縮めた HeapReAlloc の先頭。
 * - 確保できない大きさ、NULL の HeapFree。
 * - 大きさの違う 200 個のブロックを確保・解放・伸縮して、中身が混ざらないか。
 * - 同じ容量の中で縮めてから HEAP_ZERO_MEMORY で伸ばすと、前に頼んだ大きさから先が 0 になるか
 *   (容量でなく頼んだ大きさを覚えているか)。HeapSize が頼んだ大きさを返すか。
 * - 乱数で確保・伸縮 (HEAP_ZERO_MEMORY あり・なし)・解放を繰り返し、ゲストの中の写し (頼んだ大きさと
 *   中身) と毎回比べる。小さな大きさを多く選び、同じ容量の中の縮小と再伸長を何度も通る。
 *
 * アドレスの数値は書かない。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned char BYTE;

IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, SIZE_T size);
IMPORT LPVOID WINAPI HeapReAlloc(HANDLE heap, DWORD flags, LPVOID block, SIZE_T size);
IMPORT BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, LPVOID block);
IMPORT SIZE_T WINAPI HeapSize(HANDLE heap, DWORD flags, const void *block);

#define HEAP_ZERO_MEMORY 0x08u
#define MARK 1234u
#define COUNT 64u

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
        sizes[i] = 1 + (seed >> 16) % 1500;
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

/* 縮めてから同じ容量の中で HEAP_ZERO_MEMORY で伸ばす (指摘の再現)。 */
static void regrow(HANDLE heap) {
    BYTE *p = (BYTE *)HeapAlloc(heap, 0, 16);
    BYTE *q;
    DWORD i;
    DWORD zeroed = 1;
    for (i = 0; i < 16; i++) {
        p[i] = 0xA5u;
    }
    q = (BYTE *)HeapReAlloc(heap, 0, p, 1);
    line("regrow.shrunk.size", (DWORD)HeapSize(heap, 0, q));
    q = (BYTE *)HeapReAlloc(heap, HEAP_ZERO_MEMORY, q, 7);
    line("regrow.size", (DWORD)HeapSize(heap, 0, q));
    line("regrow.first", q[0] == 0xA5u);
    for (i = 1; i < 7; i++) {
        zeroed &= q[i] == 0;
    }
    line("regrow.zero", zeroed);
    line("regrow.byte1", q[1]);
    q = (BYTE *)HeapReAlloc(heap, HEAP_ZERO_MEMORY, q, 3000);
    line("regrow.far.size", (DWORD)HeapSize(heap, 0, q));
    line("regrow.far.first", q[0] == 0xA5u);
    line("regrow.far.zero", (DWORD)zero(q + 1, 2999));
    HeapFree(heap, 0, q);
}

#define SLOTS 24u
#define LIMIT 64u

static BYTE *slot[SLOTS];
static DWORD slot_size[SLOTS];
static BYTE shadow[SLOTS][LIMIT];

/* 乱数の操作列をゲストの中の写しと比べる。最初に食い違った手順の番号 (無ければ 0) を返す。 */
static DWORD wander(HANDLE heap) {
    DWORD seed = 2463534242u;
    DWORD step;
    DWORD i;
    for (step = 1; step <= 4000; step++) {
        DWORD k;
        DWORD op;
        DWORD size;
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        k = seed % SLOTS;
        op = (seed >> 8) % 4u;
        size = (seed >> 12) % 3u == 0 ? (seed >> 16) % LIMIT : (seed >> 16) % 17u;
        if (slot[k] == NULL) {
            DWORD flags = op & 1u ? HEAP_ZERO_MEMORY : 0;
            slot[k] = (BYTE *)HeapAlloc(heap, flags, size);
            if (slot[k] == NULL) {
                return step;
            }
            slot_size[k] = size;
            for (i = 0; i < size; i++) {
                if (flags != 0 && slot[k][i] != 0) {
                    return step;
                }
                slot[k][i] = (BYTE)(seed + i);
                shadow[k][i] = (BYTE)(seed + i);
            }
        } else if (op == 0) {
            if (!HeapFree(heap, 0, slot[k])) {
                return step;
            }
            slot[k] = NULL;
        } else {
            DWORD flags = op == 1 ? 0 : HEAP_ZERO_MEMORY;
            DWORD kept = size < slot_size[k] ? size : slot_size[k];
            BYTE *moved = (BYTE *)HeapReAlloc(heap, flags, slot[k], size);
            if (moved == NULL) {
                return step;
            }
            slot[k] = moved;
            for (i = 0; i < kept; i++) {
                if (moved[i] != shadow[k][i]) {
                    return step;
                }
            }
            for (i = kept; i < size; i++) {
                if (flags != 0 && moved[i] != 0) {
                    return step;
                }
                moved[i] = (BYTE)(seed ^ i);
                shadow[k][i] = (BYTE)(seed ^ i);
            }
            slot_size[k] = size;
        }
        if (slot[k] != NULL && (DWORD)HeapSize(heap, 0, slot[k]) != slot_size[k]) {
            return step;
        }
    }
    for (i = 0; i < SLOTS; i++) {
        if (slot[i] != NULL) {
            HeapFree(heap, 0, slot[i]);
        }
    }
    return 0;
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
    regrow(heap);
    line("wander.mismatch", wander(heap));
    put("heap: exit\r\n");
    ExitProcess(42);
}
