/*
 * 検査ゲスト: 閉じたハンドルの数値の再利用の順。イベントを 6 つ作り、2 番目・4 番目・3 番目の順に閉じてから
 * 3 つ作り直し、それぞれが元のどの数値か (無ければ new) を書く。続けて、作った数値の差 (4 の倍数か) を書く。
 * 行: r.<i>=<元の番号 0..5 か new>、d.<i>=<h[i+1]-h[i]>
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateEventA(LPVOID security, BOOL manual, BOOL initial, LPCSTR name);

void entry(void) {
    HANDLE h[6];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 6; i++) {
        h[i] = CreateEventA(NULL, FALSE, FALSE, NULL);
    }
    for (i = 0; i + 1 < 6; i++) {
        put("d.");
        put_hex(i);
        put("=");
        put_hex((DWORD)h[i + 1] - (DWORD)h[i]);
        put("\r\n");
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
