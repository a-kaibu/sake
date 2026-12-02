/*
 * 確保の失敗を受け取るゲスト: VirtualAlloc が NULL と ERROR_NOT_ENOUGH_MEMORY を返したら、ゲストが自分で
 * 処理して続けられるか。
 *
 * - 1 MiB の確保 (MEM_RESERVE | MEM_COMMIT) を最大 64 回続け、最初に断られた所で止める。断られたなら
 *   最後のエラーが ERROR_NOT_ENOUGH_MEMORY か。確保できたブロックは両端に書いて、混ざらないか。
 * - 一つおきに解放してから 2 MiB を頼む (空いた所は 1 MiB ずつで続いていない)。断られるなら
 *   ERROR_NOT_ENOUGH_MEMORY、確保できたなら使えて、0 で埋まっているか。
 * - 予約してから MEM_COMMIT で確定する二段の確保。断られるなら ERROR_NOT_ENOUGH_MEMORY。
 * - 全て解放した後の 1 MiB の確保は成功し、0 で埋まっているか (断られた後も確保を続けられる)。
 *
 * Windows 実機では全て確保できる。sake の試験は、ゲストのメモリの置き場所を小さくして (断片化) か、
 * 実行器の領域を伸ばさないで同じゲストを動かし、断られた道を通っても標準出力と終了コードが同じこと
 * を確かめる (どちらの道を通っても同じ行を書く)。何回確保できたかは書かない。
 */
#include "out.h"

typedef unsigned char BYTE;

#define MARK 1234u
#define ERROR_NOT_ENOUGH_MEMORY 8u
#define BLOCK 0x100000u
#define COUNT 64u

static BYTE *blocks[COUNT];

/* 断られたなら最後のエラーが ERROR_NOT_ENOUGH_MEMORY か (確保できたなら真)。 */
static DWORD refused_well(const void *p) {
    return p != NULL || GetLastError() == ERROR_NOT_ENOUGH_MEMORY;
}

static DWORD zero(const BYTE *p, DWORD size) {
    DWORD i;
    for (i = 0; i < size; i += 0x1000u) {
        if (p[i] != 0 || p[i + 0xFFFu] != 0) {
            return 0;
        }
    }
    return 1;
}

void entry(void) {
    DWORD n;
    DWORD i;
    DWORD ok = 1;
    DWORD kept = 1;
    DWORD freed = 1;
    BYTE *two;
    BYTE *reserved;
    BYTE *committed;
    BYTE *again;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("vmfail: start\r\n");

    for (n = 0; n < COUNT; n++) {
        SetLastError(MARK);
        blocks[n] = (BYTE *)VirtualAlloc(NULL, BLOCK, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
        if (blocks[n] == NULL) {
            ok = refused_well(blocks[n]);
            break;
        }
        if (!zero(blocks[n], BLOCK)) {
            kept = 0;
        }
        blocks[n][0] = (BYTE)n;
        blocks[n][BLOCK - 1] = (BYTE)(n + 1);
    }
    line("first.refused.error", ok);
    line("first.any", n > 0);
    for (i = 0; i < n; i++) {
        if (blocks[i][0] != (BYTE)i || blocks[i][BLOCK - 1] != (BYTE)(i + 1)) {
            kept = 0;
        }
    }
    line("first.kept", kept);

    for (i = 0; i < n; i += 2) {
        freed &= (DWORD)(VirtualFree(blocks[i], 0, MEM_RELEASE) != 0);
        blocks[i] = NULL;
    }
    line("halves.freed", freed);
    SetLastError(MARK);
    two = (BYTE *)VirtualAlloc(NULL, 2 * BLOCK, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    line("two.refused.error", refused_well(two));
    line("two.zero", two == NULL || zero(two, 2 * BLOCK));
    if (two != NULL) {
        two[2 * BLOCK - 1] = 7;
        line("two.freed", (DWORD)(VirtualFree(two, 0, MEM_RELEASE) != 0));
    } else {
        line("two.freed", 1);
    }

    SetLastError(MARK);
    reserved = (BYTE *)VirtualAlloc(NULL, 2 * BLOCK, MEM_RESERVE, PAGE_READWRITE);
    line("reserve", reserved != NULL);
    SetLastError(MARK);
    committed = reserved == NULL ? NULL : (BYTE *)VirtualAlloc(reserved, 2 * BLOCK, MEM_COMMIT, PAGE_READWRITE);
    line("commit.refused.error", refused_well(committed));
    line("commit.zero", committed == NULL || zero(committed, 2 * BLOCK));
    if (reserved != NULL) {
        line("reserve.freed", (DWORD)(VirtualFree(reserved, 0, MEM_RELEASE) != 0));
    } else {
        line("reserve.freed", 1);
    }

    freed = 1;
    for (i = 1; i < n; i += 2) {
        freed &= (DWORD)(VirtualFree(blocks[i], 0, MEM_RELEASE) != 0);
        blocks[i] = NULL;
    }
    line("rest.freed", freed);
    SetLastError(MARK);
    again = (BYTE *)VirtualAlloc(NULL, BLOCK, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    line("again", again != NULL);
    line("again.error", GetLastError());
    line("again.zero", again != NULL && zero(again, BLOCK));
    if (again != NULL) {
        line("again.freed", (DWORD)(VirtualFree(again, 0, MEM_RELEASE) != 0));
    }
    put("vmfail: exit\r\n");
    ExitProcess(42);
}
