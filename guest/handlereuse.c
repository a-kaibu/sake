/*
 * 閉じたハンドルの数値の再利用の順のゲスト (後に閉じた数値から使う)。イベントを 6 つ作り、2 番目・4 番目・3 番目の順に閉じてから
 * 3 つ作り直し、それぞれが元のどの数値か (無ければ new) を書く。作った数値どうしの間隔は書かない (Windows の
 * 他の部品が間にハンドルを作ることがあり、CI の Windows では 4 でない間隔も出る)。
 * 行: r.<i>=<元の番号 0..5 か new>
 */
#include "out.h"


void entry(void) {
    HANDLE h[6];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 6; i++) {
        h[i] = CreateEventA(NULL, FALSE, FALSE, NULL);
    }
    CloseHandle(h[1]);
    CloseHandle(h[3]);
    CloseHandle(h[2]);
    for (i = 0; i < 3; i++) {
        HANDLE n = CreateEventA(NULL, FALSE, FALSE, NULL);
        DWORD j;
        put("r.");
        put_hex(i);
        put("=");
        for (j = 0; j < 6; j++) {
            if (h[j] == n) {
                put_hex(j);
                break;
            }
        }
        if (j == 6) {
            put("new");
        }
        put("\r\n");
    }
    ExitProcess(42);
}
