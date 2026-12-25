/*
 * 閉じたハンドルの数値の再利用の順のゲスト (後に閉じた数値から使う)。イベントを 6 つ作り、2 番目・4 番目・3 番目の順に閉じてから
 * 3 つ作り直し、それぞれが元のどの数値か (無ければ new) を書く。作った数値どうしの間隔は書かない (Windows の
 * 他の部品が間にハンドルを作ることがあり、CI の Windows では 4 でない間隔も出る)。
 * 閉じてから作り直すまでの間に他の部品が数値を取ると、どれかが new になる。その回は順を何も示さないので、全て閉じて初めから
 * やり直す。TRIES 回とも new が出たら、最後の回をそのまま書く。
 * 行: r.<i>=<元の番号 0..5 か new>
 */
#include "out.h"

#define MADE 6
#define AGAIN 3
#define TRIES 64
#define NEW MADE

/* 一回の実験。seen[i] に、作り直した i 番目が元のどの番号かを置く。new が無ければ TRUE。 */
static BOOL reuse(DWORD *seen) {
    HANDLE h[MADE];
    HANDLE n[AGAIN];
    BOOL clean = TRUE;
    DWORD i;
    for (i = 0; i < MADE; i++) {
        h[i] = CreateEventA(NULL, FALSE, FALSE, NULL);
    }
    CloseHandle(h[1]);
    CloseHandle(h[3]);
    CloseHandle(h[2]);
    for (i = 0; i < AGAIN; i++) {
        DWORD j = 0;
        n[i] = CreateEventA(NULL, FALSE, FALSE, NULL);
        while (j < MADE && h[j] != n[i]) {
            j++;
        }
        seen[i] = j;
        clean = clean && j != NEW;
    }
    for (i = 0; i < AGAIN; i++) {
        CloseHandle(n[i]);
    }
    CloseHandle(h[0]);
    CloseHandle(h[4]);
    CloseHandle(h[5]);
    return clean;
}

void entry(void) {
    DWORD seen[AGAIN];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < TRIES && !reuse(seen); i++) {
    }
    for (i = 0; i < AGAIN; i++) {
        put("r.");
        put_hex(i);
        put("=");
        if (seen[i] == NEW) {
            put("new");
        } else {
            put_hex(seen[i]);
        }
        put("\r\n");
    }
    ExitProcess(42);
}
