/*
 * 画面のカーソルの様子の縦断シナリオ (user32 の GetCursorInfo)。体験版 47d8 は起動してから最初に触った入力がマウスかタッチかを、
 * CURSORINFO の flags が CURSOR_SUPPRESSED (2) かで見分ける。
 *
 * 構造体の大きさを替えて呼び、答え・最後のエラー (前に 1234 にする)・構造体を書く。位置は GetCursorPos と同じか、カーソルは
 * LoadCursorA の共有のカーソルの番号だけを書く。次に、カーソルの下に置いた自分のウィンドウを見せ、クラスのカーソル・SetCursor・
 * ShowCursor が flags と hCursor をどう変えるかを、ウィンドウのある間と無い間に書く。カーソルは動かさない。
 */
#include "out.h"
#include "user.h"

typedef struct {
    DWORD size;
    DWORD flags;
    HCURSOR cursor;
    POINT at;
    DWORD guard;
} CURSORINFO;

IMPORT BOOL WINAPI GetCursorInfo(CURSORINFO *info);
IMPORT BOOL WINAPI GetCursorPos(POINT *at);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI SetCursor(HCURSOR cursor);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT int WINAPI ShowCursor(BOOL show);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u
#define FILL 0xCCCCCCCCu

static const DWORD shared[] = {32512, 32513, 32514, 32515, 32642, 32643, 32644, 32645, 32646, 32648, 32649, 32650, 32651};

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_cursor(HCURSOR cursor) {
    UINT i;
    put(" cursor=");
    if (cursor == NULL) {
        put("null");
        return;
    }
    if ((DWORD)cursor == FILL) {
        put("untouched");
        return;
    }
    for (i = 0; i < sizeof shared / sizeof shared[0]; i++) {
        if (LoadCursorA(NULL, (LPCSTR)shared[i]) == cursor) {
            put_hex(shared[i]);
            return;
        }
    }
    put("other");
}

static void ask(const char *name, DWORD size) {
    CURSORINFO info;
    POINT now;
    BOOL answer;
    DWORD error;
    info.size = size;
    info.flags = FILL;
    info.cursor = (HCURSOR)FILL;
    info.at.x = (LONG)FILL;
    info.at.y = (LONG)FILL;
    info.guard = FILL;
    SetLastError(MARK);
    answer = GetCursorInfo(&info);
    error = GetLastError();
    GetCursorPos(&now);
    put(name);
    put_value(" answer", (DWORD)answer);
    put_value(" error", error);
    put_value(" size", info.size);
    put_value(" flags", info.flags);
    put_cursor(info.cursor);
    put(info.at.x == now.x && info.at.y == now.y ? " at=pointer" : (DWORD)info.at.x == FILL && (DWORD)info.at.y == FILL ? " at=untouched" : " at=other");
    put_value(" guard", info.guard);
    put("\r\n");
}

static void settle(void) {
    MSG msg;
    int i;
    for (i = 0; i < 20; i++) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
        Sleep(10);
    }
}

/* カーソルの下に自分のウィンドウが無いときの表示の数。 */
static void outside(void) {
    ShowCursor(TRUE);
    settle();
    ask("outside.more", 20);
    ShowCursor(TRUE);
    settle();
    ask("outside.more", 20);
    ShowCursor(FALSE);
    ShowCursor(FALSE);
    ask("outside.back", 20);
}

static void shown(HINSTANCE module) {
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeCursorInfo"};
    POINT now;
    HWND hwnd;
    int i;
    wc.instance = module;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32515);
    RegisterClassA(&wc);
    GetCursorPos(&now);
    hwnd = CreateWindowExA(8, "SakeCursorInfo", "SakeCursorInfo", 0x00CA0000u, now.x - 100, now.y - 100, 200, 200, NULL, NULL, module, NULL);
    settle();
    ask("hidden", 20);
    ShowWindow(hwnd, 5);
    settle();
    ask("shown", 20);
    SetCursor(LoadCursorA(NULL, (LPCSTR)32514));
    ask("wait", 20);
    SetCursor(NULL);
    ask("none", 20);
    SetCursor(LoadCursorA(NULL, (LPCSTR)32515));
    ask("cross", 20);
    for (i = 0; i < 2; i++) {
        ShowCursor(FALSE);
        ask("less", 20);
    }
    for (i = 0; i < 3; i++) {
        ShowCursor(TRUE);
        ask("more", 20);
    }
    ShowCursor(FALSE);
    ask("back", 20);
    DestroyWindow(hwnd);
    settle();
    ask("destroyed", 20);
    outside();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    /* user32 の寸法の準備は最初に済ませる (最後のエラーを変えるのは最初の呼び出しだけ)。 */
    GetSystemMetrics(0);
    put("cursorinfo: start\r\n");
    ask("size.0", 0);
    ask("size.19", 19);
    ask("size.21", 21);
    ask("size.24", 24);
    ask("plain", 20);
    outside();
    shown(GetModuleHandleA(NULL));
    SetLastError(MARK);
    put_value("null.answer", (DWORD)GetCursorInfo(NULL));
    put_value(" error", GetLastError());
    put("\r\ncursorinfo: end\r\n");
    ExitProcess(42);
}
