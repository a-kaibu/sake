/*
 * メニューの行を並べた後で項目を足したり消したりして、DrawMenuBar を呼ばないときに、行がいつ並び直るかを問うゲスト (user32。
 * Notepad++ は空のメニューを持つ窓を作ってから項目を足し、右寄せの項目を持つ行を DrawMenuBar なしで描かせる)。
 *
 * 大きさの計算・枠の描画・活性の切り替え・メニューの行の描画のメッセージ (項目の位置と長方形) を書き、各段の後でクライアントの
 * 大きさと、項目の長方形 (ウィンドウの左上から) を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI CreateMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);
IMPORT BOOL WINAPI DeleteMenu(HMENU menu, UINT position, UINT flags);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT BOOL WINAPI GetMenuItemRect(HWND hwnd, HMENU menu, UINT item, RECT *rect);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);

#define OVERLAPPED 0x00CF0000u
#define MF_HELP 0x4000u
#define MF_BYPOSITION 0x0400u
#define SW_SHOWNOACTIVATE 4
#define WM_NCPAINT 0x0085u
#define WM_NCACTIVATE 0x0086u
#define CLASS_NAME "SakeMenuLazy"

/* WM_UAHINITMENU と WM_UAHDRAWMENU の UAHMENU。 */
typedef struct {
    HMENU menu;
    HANDLE dc;
    DWORD flags;
} UAH_MENU;

static HMENU created;
static int logging;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_rect(const char *name, LONG left, LONG top, LONG right, LONG bottom) {
    put_value(name, (DWORD)left);
    put(",");
    put_hex((DWORD)top);
    put(",");
    put_hex((DWORD)right);
    put(",");
    put_hex((DWORD)bottom);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && (msg == WM_NCCALCSIZE || msg == WM_NCPAINT || msg == WM_NCACTIVATE || (msg >= 0x0091u && msg <= 0x0095u) || msg == 0x002Cu)) {
        put_value("  msg", msg);
        if (msg == 0x0091u || msg == 0x0093u) {
            const UAH_MENU *menu = (const UAH_MENU *)lparam;
            put_value(" menu_same", menu->menu == created);
            put_value(" flags", menu->flags);
        }
#ifndef _WIN64
        if (msg == 0x0094u) {
            put_value(" flags", ((const DWORD *)lparam)[8]);
        }
        if (msg == 0x0092u) {
            const DWORD *words = (const DWORD *)lparam;
            put_value(" position", words[15]);
            put_rect(" rect", (LONG)words[7], (LONG)words[8], (LONG)words[9], (LONG)words[10]);
        }
#endif
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* クライアントの大きさと、項目の長方形をウィンドウの左上から書く。 */
static void state(const char *label, HWND hwnd) {
    RECT window, rect;
    int i, count = GetMenuItemCount(created);
    put(label);
    put("\r\n");
    GetClientRect(hwnd, &rect);
    put_rect("  client", rect.left, rect.top, rect.right, rect.bottom);
    put("\r\n");
    GetWindowRect(hwnd, &window);
    for (i = 0; i < count; i++) {
        BOOL ok;
        rect.left = rect.top = rect.right = rect.bottom = 0;
        ok = GetMenuItemRect(hwnd, created, (UINT)i, &rect);
        put_value("  item", (DWORD)ok);
        if (ok)
            put_rect(" rect", rect.left - window.left, rect.top - window.top, rect.right - window.left, rect.bottom - window.top);
        put("\r\n");
    }
}

static void activated(HWND hwnd) {
    put("deactivate\r\n");
    SendMessageA(hwnd, WM_NCACTIVATE, 0, 0);
    put("activate\r\n");
    SendMessageA(hwnd, WM_NCACTIVATE, 1, 0);
}

static HWND window_with(HINSTANCE instance, HMENU menu) {
    created = menu;
    return CreateWindowExA(0, CLASS_NAME, "lazy", OVERLAPPED, 10, 20, 320, 200, NULL, menu, instance, NULL);
}

/* 空のメニューを持つ隠れた窓を作ってから、項目と右寄せの項目を足して見せる。 */
static void filled_later(HINSTANCE instance) {
    HWND hwnd;
    put("empty\r\n");
    logging = 1;
    hwnd = window_with(instance, CreateMenu());
    state("made", hwnd);
    AppendMenuA(created, 0, 100, "&File");
    AppendMenuA(created, 0, 101, "&Edit");
    AppendMenuA(created, MF_HELP, 102, "+");
    AppendMenuA(created, MF_HELP, 103, "X");
    state("appended", hwnd);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    state("shown", hwnd);
    UpdateWindow(hwnd);
    state("updated", hwnd);
    activated(hwnd);
    state("after", hwnd);
    logging = 0;
    DestroyWindow(hwnd);
}

/* 見えている窓の並べた行に、項目を足して消す。 */
static void changed_later(HINSTANCE instance) {
    HWND hwnd;
    HMENU menu = CreateMenu();
    put("shown first\r\n");
    AppendMenuA(menu, 0, 100, "&File");
    hwnd = window_with(instance, menu);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    UpdateWindow(hwnd);
    logging = 1;
    state("before", hwnd);
    AppendMenuA(menu, 0, 101, "&Edit");
    state("appended", hwnd);
    SendMessageA(hwnd, WM_NCPAINT, 1, 0);
    state("painted", hwnd);
    AppendMenuA(menu, MF_HELP, 102, "X");
    activated(hwnd);
    state("activated", hwnd);
    DeleteMenu(menu, 0, MF_BYPOSITION);
    state("deleted", hwnd);
    SendMessageA(hwnd, WM_NCPAINT, 1, 0);
    state("painted again", hwnd);
    logging = 0;
    DestroyWindow(hwnd);
}

/* 項目の長方形を問わずに、空のメニューへ足した行を、見せるときと活性の切り替えで描かせる。 */
static void drawn_unasked(HINSTANCE instance) {
    HWND hwnd;
    put("unasked hidden\r\n");
    hwnd = window_with(instance, CreateMenu());
    logging = 1;
    AppendMenuA(created, 0, 100, "&File");
    AppendMenuA(created, MF_HELP, 101, "X");
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    state("shown", hwnd);
    logging = 0;
    DestroyWindow(hwnd);
    put("unasked shown\r\n");
    hwnd = window_with(instance, CreateMenu());
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    UpdateWindow(hwnd);
    logging = 1;
    AppendMenuA(created, 0, 100, "&File");
    AppendMenuA(created, MF_HELP, 101, "X");
    activated(hwnd);
    state("activated", hwnd);
    logging = 0;
    DestroyWindow(hwnd);
}

void entry(void) {
    static WNDCLASSA wc;
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = CLASS_NAME;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menulazy: start\r\n");
    RegisterClassA(&wc);
    filled_later(wc.instance);
    changed_later(wc.instance);
    drawn_unasked(wc.instance);
    put("menulazy: end\r\n");
    ExitProcess(42);
}
