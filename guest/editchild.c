/*
 * 隠れたウィンドウの上の入力欄 (user32 の CreateWindowExA の "edit" の子)。古い体験版は名前の入力欄を始めに作り、手続きを差し替え、
 * 隠して使えなくし、文字とフォントを据える。
 *
 * - 字下げした行: 差し替えた手続き (edit) と親の手続き (main) が受けたメッセージ。0x10000 以上の値はポインタかハンドルなので big と書く。
 * - result・error: API の答えと最後のエラー (前に MARK にする)。
 * - state: ウィンドウの長方形・スタイル・見えているか・使えるか・文字。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    unsigned char italic;
    unsigned char underline;
    unsigned char strike;
    unsigned char charset;
    unsigned char out_precision;
    unsigned char clip_precision;
    unsigned char quality;
    unsigned char pitch;
    char face[32];
} LOGFONTA;

IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HANDLE WINAPI CreateFontIndirectA(const LOGFONTA *font);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);

#define MARK 1234u
#define CLASS_NAME "SakeEditChild"
#define WM_SETTEXT 0x000Cu
#define WM_GETTEXT 0x000Du
#define WM_GETTEXTLENGTH 0x000Eu
#define WM_SETFONT 0x0030u
#define WM_GETFONT 0x0031u
#define WM_COMMAND 0x0111u
#define WM_PARENTNOTIFY 0x0210u
#define EM_GETSEL 0x00B0u
#define EM_GETLIMITTEXT 0x00D5u
#define GWL_WNDPROC (-4)
#define GWL_ID (-12)
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define SHIFTJIS_CHARSET 128

static HWND window;
static HWND edit;
static WNDPROC original;

static void put_value(DWORD value) {
    put(" ");
    if (value != 0 && value == (DWORD)window) {
        put("main");
    } else if (value != 0 && value == (DWORD)edit) {
        put("edit");
    } else if (value >= 0x10000u && value < 0xFFFF0000u) {
        put("big");
    } else {
        put_hex(value);
    }
}

static void put_message(const char *who, UINT msg, WPARAM wparam, LPARAM lparam) {
    put("  ");
    put(who);
    put(" ");
    put_hex(msg);
    if (msg == WM_PARENTNOTIFY || msg == WM_COMMAND) {
        put(" ");
        put_hex(wparam);
    } else {
        put_value(wparam);
    }
    put_value((DWORD)lparam);
    put("\r\n");
}

static LRESULT CALLBACK main_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    put_message("main", msg, wparam, lparam);
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    return result;
}

static LRESULT CALLBACK edit_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    put_message("edit", msg, wparam, lparam);
    return CallWindowProcA(original, hwnd, msg, wparam, lparam);
}

static void mark(const char *name) {
    put(name);
    put("\r\n");
    SetLastError(MARK);
}

static void result(DWORD value) {
    DWORD error = GetLastError();
    put("  result");
    put_value(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void state(const char *name) {
    RECT outer;
    RECT client;
    char text[16];
    HWND was = edit;
    GetWindowRect(edit, &outer);
    GetClientRect(edit, &client);
    put(name);
    put("\r\n");
    line("  left", (DWORD)outer.left);
    line("  top", (DWORD)outer.top);
    line("  width", (DWORD)(outer.right - outer.left));
    line("  height", (DWORD)(outer.bottom - outer.top));
    line("  client_width", (DWORD)client.right);
    line("  client_height", (DWORD)client.bottom);
    line("  style", (DWORD)GetWindowLongA(edit, GWL_STYLE));
    line("  ex_style", (DWORD)GetWindowLongA(edit, GWL_EXSTYLE));
    line("  id", (DWORD)GetWindowLongA(edit, GWL_ID));
    line("  visible", (DWORD)IsWindowVisible(edit));
    line("  parent", GetParent(edit) == window);
    text[0] = '?';
    text[1] = 0;
    line("  gettext", (DWORD)CallWindowProcA(original, was, WM_GETTEXT, sizeof text, (LPARAM)text));
    put("  text=[");
    put(text);
    put("]\r\n");
    line("  length", (DWORD)CallWindowProcA(original, was, WM_GETTEXTLENGTH, 0, 0));
    line("  sel", (DWORD)CallWindowProcA(original, was, EM_GETSEL, 0, 0));
    line("  limit", (DWORD)CallWindowProcA(original, was, EM_GETLIMITTEXT, 0, 0));
}

static void fill(LOGFONTA *font, LONG weight) {
    static const char face[] = "\x82\x6C\x82\x72 \x83\x53\x83\x56\x83\x62\x83\x4E";
    DWORD i;
    unsigned char *at = (unsigned char *)font;
    for (i = 0; i < sizeof *font; i++) {
        ((volatile unsigned char *)at)[i] = 0;
    }
    font->height = 16;
    font->weight = weight;
    font->charset = SHIFTJIS_CHARSET;
    for (i = 0; i < sizeof face; i++) {
        font->face[i] = face[i];
    }
}

static void pump(const char *name) {
    MSG msg;
    put(name);
    put("\r\n");
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        put_message(msg.hwnd == edit ? "posted.edit" : "posted.main", msg.message, msg.wparam, msg.lparam);
        DispatchMessageA(&msg);
    }
}

void entry(void) {
    WNDCLASSA wc;
    LOGFONTA logical;
    HINSTANCE instance = GetModuleHandleA(NULL);
    HANDLE font;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("editchild: start\r\n");
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, CLASS_NAME, "edit", 0x86CA0000u, 104, 54, 816, 659, NULL, NULL, instance, NULL);
    SetWindowLongA(window, GWL_WNDPROC, (LONG)main_proc);
    mark("create");
    edit = CreateWindowExA(0, "edit", NULL, 0x40010000u, 0x11A, 0x108, 0xEC, 0x14, window, (HMENU)0x64, instance, NULL);
    result(edit == NULL);
    mark("userdata");
    result((DWORD)SetWindowLongA(edit, GWL_USERDATA, 0x4000));
    mark("getproc");
    original = (WNDPROC)GetWindowLongA(edit, GWL_WNDPROC);
    result(original == NULL);
    mark("setproc");
    result(SetWindowLongA(edit, GWL_WNDPROC, (LONG)edit_proc) == (LONG)original);
    state("state.created");
    mark("empty");
    result((DWORD)SendMessageA(edit, WM_SETTEXT, 0, (LPARAM) ""));
    mark("hide");
    result((DWORD)ShowWindow(edit, 0));
    mark("disable");
    result((DWORD)EnableWindow(edit, 0));
    fill(&logical, 700);
    mark("font");
    font = CreateFontIndirectA(&logical);
    result(font == NULL);
    mark("setfont");
    result((DWORD)SendMessageA(edit, WM_SETFONT, (WPARAM)font, 1));
    mark("getfont");
    result((DWORD)SendMessageA(edit, WM_GETFONT, 0, 0) == (DWORD)font);
    mark("settext");
    result((DWORD)SendMessageA(edit, WM_SETTEXT, 0, (LPARAM) ""));
    state("state.empty");
    pump("pump.hidden");
    mark("text");
    result((DWORD)SendMessageA(edit, WM_SETTEXT, 0, (LPARAM) "Abc 12"));
    state("state.text");
    mark("text.same");
    result((DWORD)SendMessageA(edit, WM_SETTEXT, 0, (LPARAM) "Abc 12"));
    state("state.text.same");
    mark("text.kana");
    result((DWORD)SendMessageA(edit, WM_SETTEXT, 0, (LPARAM) "\x82\xA0\xB1"));
    state("state.text.kana");
    mark("text.null");
    result((DWORD)SendMessageA(edit, WM_SETTEXT, 0, (LPARAM) NULL));
    state("state.text.null");
    mark("enable");
    result((DWORD)EnableWindow(edit, 1));
    mark("show");
    result((DWORD)ShowWindow(edit, 5));
    mark("hide.again");
    result((DWORD)ShowWindow(edit, 0));
    pump("pump.end");
    mark("destroy.edit");
    result((DWORD)DestroyWindow(edit));
    mark("destroy.main");
    result((DWORD)DestroyWindow(window));
    mark("deletefont");
    result((DWORD)DeleteObject(font));
    put("editchild: exit\r\n");
    ExitProcess(42);
}
