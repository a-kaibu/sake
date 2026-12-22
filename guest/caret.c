/*
 * 文字の挿入点 (caret) の縦断シナリオ (user32 の CreateCaret・SetCaretPos・GetCaretPos・DestroyCaret)。体験版 9ecf の吉里吉里は、フォーカスを受けた
 * フォームに幅 1・高さ 1 の挿入点を作り、日本語の入力の窓の置き場を挿入点の位置で決める。見せる ShowCaret は呼ばない。
 *
 * 見えるポップアップと隠れたポップアップで、作る前・作り直し・位置・大きさ 0・灰色の形・無いウィンドウ・壊した後の答えと最後のエラー、手続きに届く
 * メッセージを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "winlog.h"

IMPORT BOOL WINAPI CreateCaret(HWND hwnd, HANDLE bitmap, int width, int height);
IMPORT BOOL WINAPI SetCaretPos(int x, int y);
IMPORT BOOL WINAPI GetCaretPos(POINT *point);
IMPORT BOOL WINAPI DestroyCaret(void);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

static void caret(void) {
    POINT at = {77, 88};
    BOOL result;
    SetLastError(MARK);
    result = GetCaretPos(&at);
    put_value("  caret", (DWORD)result);
    put_value(" error", GetLastError());
    put_value(" x", (DWORD)at.x);
    put_value(" y", (DWORD)at.y);
    put("\r\n");
    drain();
}

static void create(const char *name, HWND hwnd, DWORD bitmap, int width, int height) {
    call_begin(name);
    call_end(name, (DWORD)CreateCaret(hwnd, (HANDLE)bitmap, width, height));
    caret();
}

static void move(const char *name, int x, int y) {
    call_begin(name);
    call_end(name, (DWORD)SetCaretPos(x, y));
    caret();
}

static void destroy(const char *name) {
    call_begin(name);
    call_end(name, (DWORD)DestroyCaret());
    caret();
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc = {0, naming_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeCaret"};
    HWND shown;
    HWND hidden;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("caret: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.instance = module;
    RegisterClassA(&wc);
    shown = CreateWindowExA(0, "SakeCaret", "SakeCaret", 0x80000000u, 100, 60, 200, 150, NULL, NULL, module, NULL);
    watch(0, shown, "shown");
    hidden = CreateWindowExA(0, "SakeCaret", "SakeCaret", 0x80000000u, 100, 60, 200, 150, NULL, NULL, module, NULL);
    watch(1, hidden, "hidden");
    ShowWindow(shown, 5);
    drain();
    logging = 1;
    destroy("destroy.none");
    move("move.none", 5, 6);
    create("create.hidden", hidden, 0, 2, 9);
    move("move.hidden", 9, 11);
    destroy("destroy.hidden");
    create("create", shown, 0, 1, 1);
    move("move", 30, 40);
    move("move.outside", -7, 5000);
    create("create.again", shown, 0, 1, 1);
    move("move.again", 3, 4);
    create("create.zero", shown, 0, 0, 0);
    create("create.negative", shown, 0, -3, -4);
    create("create.gray", shown, 1, 2, 8);
    create("create.null", NULL, 0, 1, 1);
    move("move.after_null", 12, 13);
    create("create.other", hidden, 0, 1, 1);
    move("move.other", 21, 22);
    call_begin("destroy.window");
    call_end("destroy.window", (DWORD)DestroyWindow(hidden));
    caret();
    move("move.gone", 1, 2);
    destroy("destroy.gone");
    create("create.last", shown, 0, 1, 1);
    destroy("destroy");
    destroy("destroy.twice");
    logging = 0;
    put("caret: end\r\n");
    ExitProcess(42);
}
