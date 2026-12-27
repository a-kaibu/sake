/*
 * 空でない題名を渡して作る、"ComboBox" を引き継いだコンボボックス (Delphi の TComboBox。体験版 b502 は題名が「ウインドウモード」)。
 * 作った直後と、項目を足して選んだ後の、文字の問い合わせの答えを書く。資源 (`guest/combotitle.rc`) は Common-Controls 6 の manifest。
 */
#include "out.h"
#include "user.h"

#define WM_GETTEXT 0x000Du
#define WM_GETTEXTLENGTH 0x000Eu

IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *wc);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int size);
IMPORT int WINAPI GetWindowTextLengthA(HWND hwnd);
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

static WNDPROC base;

static LRESULT CALLBACK parent_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK combo_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return CallWindowProcA(base, hwnd, msg, wparam, lparam);
}

static void put_text(const char *name, int length, const char *text) {
    put(name);
    put("=");
    put_hex((DWORD)length);
    put(" [");
    put(text);
    put("]\r\n");
}

static void read_all(HWND combo) {
    static const int sizes[3] = {64, 3, 1};
    char text[64];
    int i;
    line("length", (DWORD)GetWindowTextLengthA(combo));
    line("message.length", (DWORD)SendMessageA(combo, WM_GETTEXTLENGTH, 0, 0));
    for (i = 0; i < 3; i++) {
        text[0] = '?';
        text[1] = 0;
        put_text("text", GetWindowTextA(combo, text, sizes[i]), text);
    }
    text[0] = '?';
    text[1] = 0;
    put_text("message.none", (int)SendMessageA(combo, WM_GETTEXT, 0, (LPARAM)text), text);
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND parent, combo;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("combotitle: start\r\n");
    GetClassInfoA(module, "ComboBox", &wc);
    base = wc.proc;
    wc.proc = combo_proc;
    wc.instance = module;
    wc.class_name = "TComboBox";
    wc.style &= ~0x4080u;
    wc.background = NULL;
    line("registered", RegisterClassA(&wc) != 0);
    wc.proc = parent_proc;
    wc.class_name = "holder";
    wc.style = 0;
    wc.cursor = NULL;
    line("holder", RegisterClassA(&wc) != 0);
    parent = CreateWindowExA(0, "holder", "holder", 0x00CF0000u, 0, 0, 300, 200, NULL, NULL, module, NULL);
    combo = CreateWindowExA(0, "TComboBox", "Window Mode", 0x44210243u, 24, 50, 201, 21, parent, NULL, module, NULL);
    line("made", combo != NULL);
    read_all(combo);
    SendMessageA(combo, 0x143u, 0, (LPARAM)"zero");
    SendMessageA(combo, 0x143u, 0, (LPARAM)"one");
    put("added\r\n");
    read_all(combo);
    line("select", (DWORD)SendMessageA(combo, 0x14Eu, 1, 0));
    read_all(combo);
    ExitProcess(42);
}
