/*
 * 隠れた持ち主つきのポップアップの様式を WS_CHILD に書き換え、続けて SetParent で子にするゲスト (user32。Notepad++ は
 * 隠れたダイアログをこうして入れ子の板にする)。
 *
 * 書き換えの間のメッセージ (WPARAM は上の語も。x64 で負の番号を符号で広げるかが出る) と、前後の様式・拡張様式・長方形・親と
 * 持ち主を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HWND WINAPI SetParent(HWND child, HWND parent);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT HWND WINAPI GetAncestor(HWND hwnd, UINT flags);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);
IMPORT BOOL WINAPI IsChild(HWND parent, HWND hwnd);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);
#ifdef _WIN64
typedef long long LONG_PTR;
IMPORT LONG_PTR WINAPI SetWindowLongPtrA(HWND hwnd, int index, LONG_PTR value);
IMPORT LONG_PTR WINAPI GetWindowLongPtrA(HWND hwnd, int index);
#define SET_LONG SetWindowLongPtrA
#define GET_LONG GetWindowLongPtrA
#else
typedef long LONG_PTR;
IMPORT LONG WINAPI SetWindowLongA(HWND hwnd, int index, LONG value);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
#define SET_LONG SetWindowLongA
#define GET_LONG GetWindowLongA
#endif

#define CLASS_NAME "SakeRestyleChild"
#define GWL_STYLE_INDEX (-16)
#define GWL_EXSTYLE_INDEX (-20)

static HWND owner;
static int logging;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static const char *whose(HWND hwnd, HWND popup) {
    if (hwnd == NULL)
        return "none";
    if (hwnd == owner)
        return "owner";
    if (hwnd == GetDesktopWindow())
        return "desktop";
    return hwnd == popup ? "popup" : "other";
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        put_value("  msg", msg);
        put(hwnd == owner ? " owner" : "");
        put_value(" wparam", (DWORD)wparam);
#ifdef _WIN64
        put_value(" high", (DWORD)(wparam >> 32));
#endif
        if (msg == 0x007Cu || msg == 0x007Du) {
            put_value(" old", ((const DWORD *)lparam)[0]);
            put_value(" new", ((const DWORD *)lparam)[1]);
        }
        if (msg == 0x0046u || msg == 0x0047u) {
            const UINT *flags;
#ifdef _WIN64
            flags = (const UINT *)lparam + 8;
#else
            flags = (const UINT *)lparam + 6;
#endif
            put_value(" flags", *flags);
        }
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void put_rect(const char *name, const RECT *rect) {
    put_value(name, (DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
}

static void state(const char *label, HWND popup) {
    RECT window, client;
    put(label);
    put("\r\n");
    put_value("  style", (DWORD)GET_LONG(popup, GWL_STYLE_INDEX));
    put_value(" ex", (DWORD)GET_LONG(popup, GWL_EXSTYLE_INDEX));
    put("\r\n");
    GetWindowRect(popup, &window);
    GetClientRect(popup, &client);
    put_rect("  window", &window);
    put_rect(" client", &client);
    put("\r\n");
    put("  parent=");
    put(whose(GetParent(popup), popup));
    put(" ancestor=");
    put(whose(GetAncestor(popup, 1), popup));
    /* 2 は GA_ROOT、3 は GA_ROOTOWNER。 */
    put(" root=");
    put(whose(GetAncestor(popup, 2), popup));
    put(" rootowner=");
    put(whose(GetAncestor(popup, 3), popup));
    put(" owned=");
    put(whose(GetWindow(popup, 4), popup));
    put_value(" child", (DWORD)IsChild(owner, popup));
    put("\r\n");
}

static void restyle(HWND popup, int index, DWORD style) {
    LONG_PTR before;
    put(index == GWL_STYLE_INDEX ? "restyle\r\n" : "restyle extended\r\n");
    logging = 1;
    SetLastError(0x4d2);
    before = SET_LONG(popup, index, (LONG)style);
    logging = 0;
    put_value("  before", (DWORD)before);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void reparent(HWND popup, HWND parent) {
    HWND before;
    put("reparent\r\n");
    logging = 1;
    SetLastError(0x4d2);
    before = SetParent(popup, parent);
    logging = 0;
    put("  before=");
    put(whose(before, popup));
    put_value(" error", GetLastError());
    put("\r\n");
}

void entry(void) {
    static WNDCLASSA wc;
    HWND popup;
    int i;
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = CLASS_NAME;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("restylechild: start\r\n");
    RegisterClassA(&wc);
    owner = CreateWindowExA(0, CLASS_NAME, "owner", 0x00CF0000u, 10, 20, 320, 200, NULL, NULL, wc.instance, NULL);
    popup = CreateWindowExA(0x00010180u, CLASS_NAME, "panel", 0x86CD0000u, 30, 40, 200, 150, owner, NULL, wc.instance, NULL);
    for (i = 0; i < 3; i++)
        CreateWindowExA(0, "BUTTON", "b", 0x50010000u, 4, 4 + i * 24, 60, 20, popup, NULL, wc.instance, NULL);
    state("made", popup);
    restyle(popup, GWL_STYLE_INDEX, 0x40000000u);
    state("restyled", popup);
    /* -20 は GWL_EXSTYLE。 */
    restyle(popup, -20, 0);
    state("plain", popup);
    reparent(popup, owner);
    state("reparented", popup);
    restyle(popup, GWL_STYLE_INDEX, 0x50000000u);
    state("shown by style", popup);
    put("restylechild: end\r\n");
    ExitProcess(42);
}
