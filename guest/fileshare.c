/*
 * CreateFileA の共有の衝突の全ての組のゲスト。最初のハンドルを アクセス a1・共有 s1 で開いたまま、同じファイルを
 * アクセス a2・共有 s2 で開けるか。アクセスは読み・書き・読み書き (sake はアクセス 0 を扱わないので含めない)、共有は FILE_SHARE_READ|WRITE|DELETE の 8 通り。
 * 行: s.<a1*8+s1>=<24 文字: a2*8+s2 の順に、開ければ 1、ERROR_SHARING_VIOLATION なら 0、他の失敗は x>
 */
#include "out.h"

#define GENERIC_READ 0x80000000u
#define GENERIC_WRITE 0x40000000u
#define OPEN_ALWAYS 4u
#define INVALID ((HANDLE)(~0u))

static const DWORD access[3] = {GENERIC_READ, GENERIC_WRITE, GENERIC_READ | GENERIC_WRITE};

void entry(void) {
    DWORD first;
    HANDLE made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    made = CreateFileA("fileshare.dat", GENERIC_WRITE, 0, NULL, OPEN_ALWAYS, 0x80u, NULL);
    CloseHandle(made);
    for (first = 0; first < 24; first++) {
        DWORD second;
        char line[25];
        HANDLE a = CreateFileA("fileshare.dat", access[first / 8], first % 8, NULL, 3u, 0x80u, NULL);
        put("s.");
        put_hex(first);
        put("=");
        if (a == INVALID) {
            put("open-failed ");
            put_hex(GetLastError());
            put("\r\n");
            continue;
        }
        for (second = 0; second < 24; second++) {
            HANDLE b = CreateFileA("fileshare.dat", access[second / 8], second % 8, NULL, 3u, 0x80u, NULL);
            if (b != INVALID) {
                line[second] = '1';
                CloseHandle(b);
            } else {
                line[second] = GetLastError() == 32u ? '0' : 'x';
            }
        }
        line[24] = 0;
        put(line);
        put("\r\n");
        CloseHandle(a);
    }
    ExitProcess(42);
}
