/*
 * 256 色のカーソルの資源の縦断シナリオ (user32 の LoadCursorA・SetCursor・GetCursor)。体験版 47d8 (BGI) は
 * 実行ファイルの番号 106 の 32x32・8 ビットのカーソルを読む。
 *
 * ハンドルの数値は書かず、NULL か、どれと同じかだけを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT HANDLE WINAPI LoadCursorA(HANDLE instance, LPCSTR name);
IMPORT HANDLE WINAPI SetCursor(HANDLE cursor);
IMPORT HANDLE WINAPI GetCursor(void);
IMPORT BOOL WINAPI DestroyCursor(HANDLE cursor);

#define MARK 1234u
#define ID(n) ((LPCSTR)(DWORD)(n))

void entry(void) {
    HANDLE module = GetModuleHandleA(NULL);
    HANDLE cursor;
    HANDLE again;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cursor8: start\r\n");
    SetLastError(MARK);
    cursor = LoadCursorA(module, ID(106));
    line("loaded", cursor != NULL);
    line("loaded.error", GetLastError());
    SetLastError(MARK);
    again = LoadCursorA(module, ID(106));
    line("again.same", again == cursor);
    line("again.error", GetLastError());
    line("arrow.differs", LoadCursorA(NULL, ID(32512)) != cursor);
    SetLastError(MARK);
    SetCursor(cursor);
    line("set.error", GetLastError());
    line("current", GetCursor() == cursor);
    SetLastError(MARK);
    line("destroy", (DWORD)DestroyCursor(cursor));
    line("destroy.error", GetLastError());
    line("after_destroy.same", LoadCursorA(module, ID(106)) == cursor);
    /* 使う色の数の欄が 0 (8 ビットの全ての色) の像。体験版 47d8 のカーソルはこの形。 */
    SetLastError(MARK);
    again = LoadCursorA(module, ID(107));
    line("all_colors.loaded", again != NULL);
    line("all_colors.error", GetLastError());
    line("all_colors.differs", again != cursor);
    line("all_colors.same", LoadCursorA(module, ID(107)) == again);
    put("cursor8: exit\r\n");
    ExitProcess(42);
}
