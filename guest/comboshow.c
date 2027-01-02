/*
 * 画面に出した CBS_DROPDOWN の ComboBox が親に送る色の知らせと描く画素 (user32、コモンコントロール版 5.82)。
 *
 * 親は WM_CTLCOLOR* に DC の色を替えて赤いブラシを返す。見せた後の親と欄の手続きが受けるメッセージ、色の知らせの宛て先と送り元と
 * DC の色、欄のクライアントの画素 (色ごとの数と全部の FNV-1a) を、有効と無効の欄で書く。
 */
#include "out.h"
#include "user.h"

IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);
IMPORT ATOM WINAPI RegisterClassW(const void *class_info);
IMPORT HINSTANCE WINAPI GetModuleHandleW(const unsigned short *name);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, const unsigned short *class_name, const unsigned short *name, DWORD style,
                                   int x, int y, int cx, int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefWindowProcW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LONG WINAPI GetWindowLongW(HWND hwnd, int index);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT int WINAPI GetClassNameW(HWND hwnd, unsigned short *name, int count);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);

static int logging;
static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}
static void put_wide(const char *name, const unsigned short *text) {
    int index;
    put(name);
    put("=");
    for (index = 0; index < 63 && text[index]; index++) {
        char one[2];
        one[0] = (char)text[index];
        one[1] = 0;
        put(one);
    }
}
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT void *WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, void *dc);
IMPORT BOOL WINAPI SetPixel(void *dc, int x, int y, DWORD color);
IMPORT DWORD WINAPI GetPixel(void *dc, int x, int y);
IMPORT BOOL WINAPI DeleteObject(void *object);

IMPORT LONG WINAPI SetWindowLongW(HWND hwnd, int index, LONG value);
IMPORT LRESULT WINAPI CallWindowProcW(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT void *WINAPI CreateSolidBrush(DWORD color);
IMPORT DWORD WINAPI SetTextColor(void *dc, DWORD color);
IMPORT DWORD WINAPI SetBkColor(void *dc, DWORD color);
IMPORT int WINAPI SetBkMode(void *dc, int mode);
IMPORT DWORD WINAPI GetTextColor(void *dc);
IMPORT DWORD WINAPI GetBkColor(void *dc);
IMPORT int WINAPI GetBkMode(void *dc);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI RedrawWindow(HWND hwnd, const RECT *rect, void *region, UINT flags);

static HWND tinted_ex;
static HWND tinted_combo;
static HWND tinted_edit;
static void *tint;
static WNDPROC combo_proc;

static const char *who(HWND window) {
    return window == tinted_ex ? "ex" : window == tinted_combo ? "combo" : window == tinted_edit ? "edit" : "other";
}

static void colour_message(const char *receiver, UINT msg, WPARAM wparam, LPARAM lparam) {
    void *dc = (void *)wparam;
    put("  ");
    put(receiver);
    put_value(" msg", msg);
    put(" from=");
    put(who((HWND)lparam));
    put_value(" text", GetTextColor(dc));
    put_value(" back", GetBkColor(dc));
    put_value(" mode", (DWORD)GetBkMode(dc));
    put("\r\n");
}

static void arrived(const char *receiver, UINT msg, LPARAM lparam) {
    if (logging && (msg == 0x14u || msg == 0x318u || msg == 0xFu)) {
        put("  ");
        put(receiver);
        put_value(" got", msg);
        put_value(" lparam", msg == 0x318u ? (DWORD)lparam : 0);
        put("\r\n");
    }
}

static LRESULT CALLBACK combo_watch(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    arrived("combo", msg, lparam);
    if (logging && msg >= 0x132u && msg <= 0x138u) {
        colour_message("combo", msg, wparam, lparam);
    }
    return CallWindowProcW(combo_proc, hwnd, msg, wparam, lparam);
}

IMPORT BOOL WINAPI GetViewportOrgEx(void *dc, POINT *point);
IMPORT BOOL WINAPI GetWindowOrgEx(void *dc, POINT *point);
IMPORT int WINAPI GetClipBox(void *dc, RECT *rect);

static void origins(WPARAM wparam) {
    void *dc = (void *)wparam;
    POINT view = {0, 0};
    POINT window = {0, 0};
    RECT box = {0, 0, 0, 0};
    GetViewportOrgEx(dc, &view);
    GetWindowOrgEx(dc, &window);
    GetClipBox(dc, &box);
    put_value("    view.x", (DWORD)view.x);
    put_value(" view.y", (DWORD)view.y);
    put_value(" window.x", (DWORD)window.x);
    put_value(" window.y", (DWORD)window.y);
    put_value(" clip.left", (DWORD)box.left);
    put_value(" clip.top", (DWORD)box.top);
    put_value(" clip.right", (DWORD)box.right);
    put_value(" clip.bottom", (DWORD)box.bottom);
    put("\r\n");
}

static LRESULT CALLBACK tint_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    arrived("parent", msg, lparam);
    if (logging && (msg == 0x14u || msg == 0x318u)) {
        origins(wparam);
    }
    if (msg >= 0x132u && msg <= 0x138u && logging) {
        colour_message("parent", msg, wparam, lparam);
        SetTextColor((void *)wparam, 0x0000FF00u);
        SetBkColor((void *)wparam, 0x00FF0000u);
        return (LRESULT)tint;
    }
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

/* 欄の画素のうち、親が返したブラシの色、背景色、文字色のもの。 */
static void sample(HWND ex) {
    void *dc = GetDC(ex);
    RECT rect;
    int x;
    int y;
    DWORD brushed = 0;
    DWORD backed = 0;
    DWORD texted = 0;
    DWORD hash = 0x811C9DC5u;
    GetClientRect(ex, &rect);
    for (y = 0; y < rect.bottom; y++) {
        for (x = 0; x < rect.right; x++) {
            DWORD pixel = GetPixel(dc, x, y);
            brushed += pixel == 0x000000FFu;
            backed += pixel == 0x00FF0000u;
            texted += pixel == 0x0000FF00u;
            hash = (hash ^ pixel) * 0x01000193u;
        }
    }
    put_value(" hash", hash);
    put_value(" brushed", brushed);
    put_value(" backed", backed);
    put_value(" texted", texted);
    put_value(" left", GetPixel(dc, 6, rect.bottom / 2));
    put_value(" right", GetPixel(dc, rect.right - 30, rect.bottom / 2));
    put("\r\n");
    ReleaseDC(ex, dc);
}

IMPORT int WINAPI GetObjectW(void *object, int size, void *out_buffer);

/* 窓の WM_GETFONT のフォントの高さと太さと字体。 */
static void font_of(const char *name, HWND window) {
    struct {
        LONG height, width, escapement, orientation, weight;
        unsigned char flags[8];
        unsigned short face[32];
    } font;
    void *handle = (void *)SendMessageW(window, 0x31u, 0, 0);
    int got;
    put(name);
    put_value(" font", handle != 0);
    font.face[0] = 0;
    font.height = font.weight = 0;
    got = handle ? GetObjectW(handle, sizeof font, &font) : 0;
    put_value(" got", (DWORD)got);
    put_value(" height", (DWORD)font.height);
    put_value(" weight", (DWORD)font.weight);
    put_wide(" face", font.face);
    put("\r\n");
}

/* 版ごとの、素の ComboBox が親に送るもの。 */
static void plain(HINSTANCE instance, const char *name, DWORD style, int enabled) {
    static const unsigned short TINT_CLASS[] = {'S', 'a', 'k', 'e', 'T', 'i', 'n', 't', 0};
    static const unsigned short COMBO_CLASS[] = {'C', 'o', 'm', 'b', 'o', 'B', 'o', 'x', 0};
    static const unsigned short ITEM_TEXT[] = {'D', 'o', 'c', 's', 0};
    HWND window;
    HWND combo;

    put("== plain ");
    put(name);
    put("\r\n");
    tint = CreateSolidBrush(0x000000FFu);
    window = CreateWindowExW(0, TINT_CLASS, 0, 0x00CF0000u, 40, 40, 400, 200, 0, 0, instance, 0);
    combo = CreateWindowExW(0, COMBO_CLASS, 0, style, 10, 8, 200, 120, window, (HMENU)13, instance, 0);
    tinted_ex = 0;
    tinted_combo = combo;
    tinted_edit = 0;
    combo_proc = (WNDPROC)SetWindowLongW(combo, -4, (LONG)combo_watch);
    SendMessageW(combo, 0x143u, 0, (LPARAM)ITEM_TEXT);
    SendMessageW(combo, 0x14Eu, 0, 0);
    font_of("combo", combo);
    logging = 1;
    put("show\r\n");
    EnableWindow(combo, enabled);
    ShowWindow(window, 5);
    UpdateWindow(window);
    sample(combo);
    logging = 0;
    DestroyWindow(window);
    DeleteObject(tint);
}

static void run(void) {
    static const unsigned short TINT_CLASS_NAME[] = {'S', 'a', 'k', 'e', 'T', 'i', 'n', 't', 0};
    static struct {
        UINT style;
        WNDPROC proc;
        int extra[2];
        HINSTANCE instance;
        void *icon;
        void *cursor;
        void *background;
        const unsigned short *menu;
        const unsigned short *name;
    } window_class;
    HINSTANCE instance = GetModuleHandleW(0);
    window_class.proc = tint_proc;
    window_class.instance = instance;
    window_class.background = (void *)6;
    window_class.name = TINT_CLASS_NAME;
    RegisterClassW(&window_class);
    plain(instance, "dropdown", 0x50000042u, 1);
    plain(instance, "dropdown.disabled", 0x50000042u, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("comboshow: start\r\n");
    run();
    put("comboshow: end\r\n");
    ExitProcess(42);
}
