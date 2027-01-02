/*
 * ダイアログの外で CreateWindowExA と CreateWindowExW から作る ComboBox を問うゲスト (user32)。
 *
 * ゲストのクラスの見えない親の中に、CBS_DROPDOWN の ComboBox を、フォントを設定せずに作る。
 * 作る・壊すあいだに親の手続きが受けるメッセージ、できたウィンドウの様式と大きさ、中のウィンドウ、項目の高さと一覧の長方形、
 * 項目を足して選んだ後の答え、WM_SETFONT の後の大きさを書く。
 */
#include "winlog.h"

IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, const unsigned short *class_name, const unsigned short *name, DWORD style,
                                   int x, int y, int cx, int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int max);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT void *WINAPI GetStockObject(int object);

static HINSTANCE module;
static HWND parent;

static const unsigned short COMBO_WIDE[] = {'C', 'o', 'm', 'b', 'o', 'B', 'o', 'x', 0};
static const unsigned short TITLE_WIDE[] = {'w', 'i', 'd', 'e', 0};

static void put_class(const char *name, HWND window) {
    char text[32];
    text[0] = 0;
    GetClassNameA(window, text, 32);
    put(name);
    put("=");
    put(text);
}

static void send(const char *name, HWND combo, UINT msg, WPARAM wparam, LPARAM lparam) {
    call_begin(name);
    call_end(name, (DWORD)SendMessageA(combo, msg, wparam, lparam));
}

static void put_text(HWND combo) {
    char text[32];
    text[0] = 0;
    GetWindowTextA(combo, text, 32);
    put("text=");
    put(text);
    put("\r\n");
}

/* WM_GETFONT の答えが 0 か、`font` か。 */
static void put_font(HWND combo, void *font) {
    call_begin("font.get");
    void *got = (void *)SendMessageA(combo, 0x31u, 0, 0);
    call_end("font.get", got == NULL ? 0u : got == font ? 1u : 2u);
}

static void sizes(HWND combo) {
    RECT rect;
    put_family("combo", combo);
    send("height.field", combo, 0x154u, (WPARAM)-1, 0);
    send("height.item", combo, 0x154u, 0, 0);
    call_begin("dropped");
    call_end("dropped", (DWORD)SendMessageA(combo, 0x152u, 0, (LPARAM)&rect));
    put_rect("dropped", &rect);
    put("\r\n");
}

static void inner(HWND combo) {
    HWND child = GetWindow(combo, GW_CHILD);
    while (child != NULL) {
        put_class("inner", child);
        put_value(" id", (DWORD)GetDlgCtrlID(child));
        put("\r\n");
        put_family("inner", child);
        child = GetWindow(child, 2u /* GW_HWNDNEXT */);
    }
}

static void probe(const char *name, HWND combo) {
    void *font = GetStockObject(17 /* DEFAULT_GUI_FONT */);
    watch(1, combo, "combo");
    put_value("made", combo != NULL);
    put_class(" class", combo);
    put("\r\n");
    sizes(combo);
    inner(combo);
    put_font(combo, font);
    put_text(combo);
    send("add.one", combo, 0x143u, 0, (LPARAM) "one");
    send("add.two", combo, 0x143u, 0, (LPARAM) "two");
    send("select", combo, 0x14Eu, 1, 0);
    send("count", combo, 0x146u, 0, 0);
    put_text(combo);
    send("font.set", combo, 0x30u, (WPARAM)font, 0);
    sizes(combo);
    inner(combo);
    put_font(combo, font);
    put_text(combo);
    call_begin("destroy");
    call_end("destroy", (DWORD)DestroyWindow(combo));
    put(name);
    put(".end\r\n");
}

static HWND make(int wide, int id) {
    HWND combo;
    call_begin("create");
    if (wide) {
        combo = CreateWindowExW(0, COMBO_WIDE, TITLE_WIDE, 0x50200002u /* CBS_DROPDOWN */, 10, 8, 120, 90, parent,
                                (HMENU)(__SIZE_TYPE__)id, module, NULL);
    } else {
        combo = CreateWindowExA(0, "COMBOBOX", "ansi", 0x50200002u, 10, 8, 120, 90, parent, (HMENU)(__SIZE_TYPE__)id, module, NULL);
    }
    call_end("create", combo != NULL);
    return combo;
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("combomake: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = log_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)16;
    wc.menu_name = NULL;
    wc.class_name = "SakeComboParent";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeComboParent", "parent", 0x00CF0000u, 100, 60, 300, 200, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    logging = 1;
    put("== ansi\r\n");
    probe("ansi", make(0, 10));
    put("== wide\r\n");
    probe("wide", make(1, 11));
    logging = 0;
    DestroyWindow(parent);
    put("combomake: end\r\n");
    ExitProcess(42);
}
