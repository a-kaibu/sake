/*
 * メニューの行の記号の文字の幅。Notepad++ の右寄せの項目 (＋・▼・✕) と、幅を引くための "A" を一文字ずつの項目にして、
 * 各項目の長方形の幅と高さを書く。項目の幅は文字の幅に固定の余白を足した値なので、"A" の幅との差が文字の幅になる。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR16;

IMPORT HMENU WINAPI CreateMenu(void);
IMPORT BOOL WINAPI AppendMenuW(HMENU menu, UINT flags, UINT_PTR id, const WCHAR16 *name);
IMPORT BOOL WINAPI GetMenuItemRect(HWND hwnd, HMENU menu, UINT item, RECT *rect);

static const DWORD SYMBOLS[] = {0x0041, 0x2715, 0x25bc, 0xff0b, 0x002b, 0x25b2, 0x25b6, 0x25c0, 0x2716, 0x00d7};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    WNDCLASSA class = {0};
    class.proc = DefWindowProcA;
    class.instance = GetModuleHandleA(NULL);
    class.class_name = "SakeSymbols";
    RegisterClassA(&class);
    HMENU menu = CreateMenu();
    for (DWORD i = 0; i < sizeof SYMBOLS / sizeof SYMBOLS[0]; i++) {
        WCHAR16 name[2] = {(WCHAR16)SYMBOLS[i], 0};
        AppendMenuW(menu, 0, 100 + i, name);
    }
    HWND window = CreateWindowExA(0, "SakeSymbols", "symbols", 0x00cf0000u, 20, 50, 640, 480, NULL, menu, class.instance, NULL);
    for (DWORD i = 0; i < sizeof SYMBOLS / sizeof SYMBOLS[0]; i++) {
        RECT rect = {0, 0, 0, 0};
        BOOL ok = GetMenuItemRect(window, menu, i, &rect);
        put_hex(SYMBOLS[i]);
        line(" ok", (DWORD)ok);
        line(" width", (DWORD)(rect.right - rect.left));
        line(" height", (DWORD)(rect.bottom - rect.top));
    }
    DestroyWindow(window);
    ExitProcess(42);
}
