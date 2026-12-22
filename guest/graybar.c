/*
 * 灰色 (GRAYED) と無効 (INACTIVE) の印のある最上段の項目を持つメニューの行を、隠れたウィンドウの上に並べる (user32 の LoadMenuA・GetMenuState・
 * CreateWindowExA・GetMenuItemRect)。資源は guest/graybar.rc。
 *
 * - state.*: 資源から読んだ項目の GetMenuState。
 * - init・measure: ウィンドウを作る間に届く WM_UAHINITMENU (0x93) と WM_UAHMEASUREMENUITEM (0x94) の引数の語と、既定の処理が書いた後の語。
 *   ハンドルの語 (メニュー・DC・サブメニュー) は書かずに、項目の番号の語はサブメニューなら sub と書く。
 * - rect.*: 並べた項目の長方形 (ウィンドウの左上から)。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI GetMenuItemRect(HWND hwnd, HMENU menu, UINT item, RECT *rect);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);

#define OVERLAPPED 0x00CF0000u
#define BY_POSITION 0x0400u
#define TOPS 6
#define MEASURE_WORDS 23

static HMENU bar;

static void put_words(const char *name, const DWORD *words) {
    int i;
    put(name);
    for (i = 0; i < MEASURE_WORDS; i++) {
        if (i == 6 || i == 7) {
            continue;
        }
        put(i == 0 ? "=" : ",");
        if (i == 2 && words[i] > 0xFFFFu) {
            put("sub");
        } else {
            put_hex(words[i]);
        }
    }
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (msg == 0x0093u) {
        line("init.flags", ((const DWORD *)lparam)[2]);
    }
    if (msg != 0x0094u) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    put_words("measure.before", (const DWORD *)lparam);
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    put_words("measure.after", (const DWORD *)lparam);
    return result;
}

static void state(const char *name, HMENU menu, UINT item) {
    line(name, GetMenuState(menu, item, BY_POSITION) & 0xFFu);
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE instance;
    HWND hwnd;
    RECT frame;
    RECT rect;
    UINT i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    instance = GetModuleHandleA(NULL);
    wc.proc = proc;
    wc.instance = instance;
    wc.class_name = "SakeGrayBar";
    line("class", RegisterClassA(&wc) != 0);
    bar = LoadMenuA(instance, "GRAYBAR");
    for (i = 0; i < TOPS; i++) {
        state("state.top", bar, i);
    }
    state("state.inside", GetSubMenu(bar, 4), 0);
    state("state.within", GetSubMenu(bar, 4), 1);
    state("state.deep", GetSubMenu(bar, 5), 0);
    hwnd = CreateWindowExA(0, "SakeGrayBar", "gray", OVERLAPPED, 0, 0, 480, 240, NULL, bar, instance, NULL);
    line("window", hwnd != NULL);
    GetWindowRect(hwnd, &frame);
    for (i = 0; i < TOPS; i++) {
        line("rect", (DWORD)GetMenuItemRect(hwnd, bar, i, &rect));
        line("  left", (DWORD)(rect.left - frame.left));
        line("  top", (DWORD)(rect.top - frame.top));
        line("  right", (DWORD)(rect.right - frame.left));
        line("  bottom", (DWORD)(rect.bottom - frame.top));
    }
    put("graybar: exit\r\n");
    ExitProcess(42);
}
