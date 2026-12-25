/*
 * 文字のメッセージ (WM_CHAR) を取り出したときの最後のエラーの縦断シナリオ (user32 の PeekMessageA・PeekMessageW・GetMessageA・
 * GetMessageW)。
 *
 * W のクラスと A のクラスの隠れたウィンドウへ空白のキー (Shift と CapsLock で変わらない) を投函して TranslateMessage で WM_CHAR に
 * し、四つの関数で二度ずつ取り出す。取り出す前に最後のエラーを 1234 にし、取り出した番号・文字と、その後の最後のエラーを書く。
 * 範囲を WM_CHAR だけにした場合と全てにした場合、残して見る (PM_NOREMOVE) 場合、何も無い場合も見る。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"
#include "userw.h"

IMPORT HINSTANCE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT BOOL WINAPI PostMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PeekMessageW(MSG *msg, HWND hwnd, UINT first, UINT last, UINT remove);
IMPORT int WINAPI GetMessageW(MSG *msg, HWND hwnd, UINT first, UINT last);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);

#define MARK 1234u
#define WM_KEYDOWN 0x0100u
#define WM_CHAR 0x0102u

typedef enum { PEEK_A, PEEK_W, GET_A, GET_W } Way;

static const char *const WAYS[4] = {"peek_a", "peek_w", "get_a", "get_w"};

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void take(const char *name, Way way, HWND hwnd, UINT first, UINT last, UINT flags) {
    MSG msg;
    DWORD got;
    DWORD error;
    msg.message = 0;
    msg.wparam = 0;
    SetLastError(MARK);
    switch (way) {
    case PEEK_A:
        got = (DWORD)PeekMessageA(&msg, hwnd, first, last, flags);
        break;
    case PEEK_W:
        got = (DWORD)PeekMessageW(&msg, hwnd, first, last, flags);
        break;
    case GET_A:
        got = (DWORD)GetMessageA(&msg, hwnd, first, last);
        break;
    default:
        got = (DWORD)GetMessageW(&msg, hwnd, first, last);
        break;
    }
    error = GetLastError();
    put("  ");
    put(name);
    put(".");
    put(WAYS[way]);
    put_value("", got);
    put_value(" message", msg.message);
    put_value(" wparam", msg.wparam);
    put_value(" error", error);
    put("\r\n");
}

static void translated(HWND hwnd) {
    MSG msg;
    DWORD got;
    PostMessageW(hwnd, WM_KEYDOWN, 0x20u, 0x00390001);
    PeekMessageW(&msg, hwnd, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    SetLastError(MARK);
    got = (DWORD)TranslateMessage(&msg);
    put_value("  translate", got);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void round_of(HWND hwnd) {
    Way way;
    for (way = PEEK_A; way <= GET_W; way++) {
        translated(hwnd);
        take("range", way, hwnd, WM_CHAR, WM_CHAR, PM_REMOVE);
    }
    for (way = PEEK_A; way <= GET_W; way++) {
        PostMessageW(hwnd, WM_KEYDOWN, 0x20u, 0x00390001);
        take("key", way, hwnd, WM_KEYDOWN, WM_CHAR, PM_REMOVE);
        translated(hwnd);
        take("both", way, hwnd, WM_KEYDOWN, WM_CHAR, PM_REMOVE);
    }
    translated(hwnd);
    take("kept", PEEK_A, hwnd, WM_CHAR, WM_CHAR, 0u);
    take("kept", PEEK_W, hwnd, WM_CHAR, WM_CHAR, 0u);
    take("kept_other", PEEK_W, hwnd, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    take("removed", PEEK_W, hwnd, WM_CHAR, WM_CHAR, PM_REMOVE);
    take("empty", PEEK_W, hwnd, WM_CHAR, WM_CHAR, PM_REMOVE);
    take("empty", PEEK_A, hwnd, WM_CHAR, WM_CHAR, PM_REMOVE);
}

void entry(void) {
    WNDCLASSEXW w;
    WNDCLASSA a;
    HWND wide;
    HWND ansi;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("charmsg: start\r\n");
    w.size = sizeof(w);
    w.style = 0;
    w.proc = DefWindowProcW;
    w.class_extra = 0;
    w.window_extra = 0;
    w.instance = GetModuleHandleW(NULL);
    w.icon = NULL;
    w.cursor = NULL;
    w.background = NULL;
    w.menu_name = NULL;
    w.class_name = L"SakeCharWide";
    w.icon_small = NULL;
    RegisterClassExW(&w);
    a.style = 0;
    a.proc = DefWindowProcA;
    a.class_extra = 0;
    a.window_extra = 0;
    a.instance = w.instance;
    a.icon = NULL;
    a.cursor = NULL;
    a.background = NULL;
    a.menu_name = NULL;
    a.class_name = "SakeCharAnsi";
    RegisterClassA(&a);
    wide = CreateWindowExW(0, L"SakeCharWide", L"wide", WS_POPUP, 0, 0, 100, 100, NULL, NULL, w.instance, NULL);
    ansi = CreateWindowExA(0, "SakeCharAnsi", "ansi", WS_POPUP, 0, 0, 100, 100, NULL, NULL, w.instance, NULL);
    put("ansi\r\n");
    round_of(ansi);
    put("wide\r\n");
    round_of(wide);
    put("charmsg: end\r\n");
    ExitProcess(42);
}
