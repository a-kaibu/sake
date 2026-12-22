/*
 * 無いウィンドウへの ShowWindow の縦断シナリオ。体験版 9e38 は FindWindowW("Shell_TrayWnd") の答えを確かめずに ShowWindow へ渡す
 * (見つからなければ NULL)。NULL・無い番号・壊したウィンドウの番号へ、表示の指定を替えて呼び、答えと最後のエラー (前に 1234 に
 * する) を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

#define MARK 1234u

static void shows(const char *name, HWND hwnd) {
    static const int COMMANDS[] = {0, 1, 5, 9, 10, 99};
    DWORD i;
    for (i = 0; i < sizeof(COMMANDS) / sizeof(COMMANDS[0]); i++) {
        BOOL got;
        DWORD error;
        SetLastError(MARK);
        got = ShowWindow(hwnd, COMMANDS[i]);
        error = GetLastError();
        put(name);
        put(".");
        put_hex((DWORD)COMMANDS[i]);
        put("=");
        put_hex((DWORD)got);
        put(" error=");
        put_hex(error);
        put("\r\n");
    }
}

void entry(void) {
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showmissing: start\r\n");
    window = CreateWindowExA(0, "STATIC", "gone", 0, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
    put("made=");
    put_hex(window != NULL);
    put("\r\n");
    DestroyWindow(window);
    shows("destroyed", window);
    shows("null", NULL);
    shows("garbage", (HWND)0x7FFF1234u);
    put("showmissing: exit\r\n");
    ExitProcess(42);
}
