/*
 * デスクトップのウィンドウの縦断シナリオ (user32 の GetDesktopWindow)。古い体験版は起動で GetDesktopWindow を呼び、
 * 画面の大きさを読む。
 *
 * - once: プロセスで最初の user32 の関数として GetDesktopWindow を呼んだ後の、最初の GetSystemMetrics(SM_CXSCREEN) の
 *   前と後の最後のエラー (前に 1234 にする。GetSystemMetrics の準備を共にするか)。
 * - handle: 答えの値 (Windows は全てのプロセスに同じ値を返す)、二度目も同じか、IsWindow。
 * - window・client: GetWindowRect・GetClientRect の答えと長方形。style・ex_style: 様式。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)

static void rect_line(const char *what, BOOL ok, const RECT *rect) {
    put(what);
    put("=");
    put_hex(ok);
    put(" rect=");
    put_hex((DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
    put("\r\n");
}

void entry(void) {
    HWND desktop;
    RECT rect;
    BOOL ok;
    DWORD before;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("desktopwin: start\r\n");
    SetLastError(MARK);
    desktop = GetDesktopWindow();
    before = GetLastError();
    GetSystemMetrics(0);
    put("once=");
    put_hex(before);
    put(",");
    put_hex(GetLastError());
    put("\r\n");
    put("handle=");
    put_hex((DWORD)desktop);
    put(" same=");
    put_hex(desktop == GetDesktopWindow());
    put(" is_window=");
    put_hex(IsWindow(desktop));
    put("\r\n");
    ok = GetWindowRect(desktop, &rect);
    rect_line("window", ok, &rect);
    ok = GetClientRect(desktop, &rect);
    rect_line("client", ok, &rect);
    put("style=");
    put_hex((DWORD)GetWindowLongA(desktop, GWL_STYLE));
    put(" ex_style=");
    put_hex((DWORD)GetWindowLongA(desktop, GWL_EXSTYLE));
    put("\r\n");
    put("desktopwin: exit\r\n");
    ExitProcess(42);
}
