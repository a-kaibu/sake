/*
 * クラス名で作った状態の帯 (msctls_statusbar32) へ、区画と文字と長方形を問うメッセージを直に送るゲスト。x64 では番地を取る
 * 引数が user32 を通って 32 ビットの帯の手続きへ渡る。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const void *controls);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, const unsigned short *class_name, const unsigned short *name, DWORD style,
                                   int x, int y, int cx, int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define SB_SETPARTS_ 0x404u
#define SB_GETPARTS_ 0x406u
#define SB_GETBORDERS_ 0x407u
#define SB_GETRECT_ 0x40Au
#define SB_SETTEXTW_ 0x40Bu
#define SB_GETTEXTLENGTHW_ 0x40Cu
#define SB_GETTEXTW_ 0x40Du
#define SB_ISSIMPLE_ 0x40Eu

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put("\r\n");
}

void entry(void) {
    static const DWORD controls[2] = {8, 0x4};
    WNDCLASSA class_ = {0};
    static const unsigned short STATUS[] = {'m', 's', 'c', 't', 'l', 's', '_', 's', 't', 'a', 't', 'u', 's', 'b', 'a', 'r', '3', '2', 0};
    static const unsigned short ABC[] = {'a', 'b', 'c', 0};
    static const int sizes[3] = {100, 220, -1};
    int parts[3] = {0, 0, 0};
    int borders[3] = {-1, -1, -1};
    unsigned short text[16] = {0};
    RECT rect = {0, 0, 0, 0};
    HWND owner;
    HWND bar;
    int i;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("statuswide: start\r\n");
    put_value("init", (DWORD)InitCommonControlsEx(controls));
    class_.proc = DefWindowProcA;
    class_.instance = GetModuleHandleA(NULL);
    class_.class_name = "SakeStatusWide";
    RegisterClassA(&class_);
    owner = CreateWindowExA(0, "SakeStatusWide", "", 0x00CF0000u, 0, 0, 600, 400, NULL, NULL, class_.instance, NULL);
    bar = CreateWindowExW(0, STATUS, 0, 0x50000000u, 0, 0, 0, 0, owner, (HMENU)5, 0, 0);
    put_value("made", bar != 0);
    put_value("setparts", (DWORD)SendMessageW(bar, SB_SETPARTS_, 3, (LPARAM)sizes));
    put_value("getparts", (DWORD)SendMessageW(bar, SB_GETPARTS_, 3, (LPARAM)parts));
    for (i = 0; i < 3; i++) {
        put_value(" end", (DWORD)parts[i]);
    }
    put_value("settext", (DWORD)SendMessageW(bar, SB_SETTEXTW_, 1, (LPARAM)ABC));
    put_value("length", (DWORD)SendMessageW(bar, SB_GETTEXTLENGTHW_, 1, 0));
    put_value("gettext", (DWORD)SendMessageW(bar, SB_GETTEXTW_, 1, (LPARAM)text));
    put(" text=");
    for (i = 0; i < 16 && text[i]; i++) {
        char one[2] = {(char)text[i], 0};
        put(one);
    }
    put("\r\n");
    put_value("getrect", (DWORD)SendMessageW(bar, SB_GETRECT_, 1, (LPARAM)&rect));
    put_value(" left", (DWORD)rect.left);
    put_value(" top", (DWORD)rect.top);
    put_value(" right", (DWORD)rect.right);
    put_value(" bottom", (DWORD)rect.bottom);
    put_value("borders", (DWORD)SendMessageW(bar, SB_GETBORDERS_, 0, (LPARAM)borders));
    for (i = 0; i < 3; i++) {
        put_value(" border", (DWORD)borders[i]);
    }
    put_value("simple", (DWORD)SendMessageW(bar, SB_ISSIMPLE_, 0, 0));
    put("statuswide: end\r\n");
    ExitProcess(42);
}
