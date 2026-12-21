/*
 * 起動のときの設定の窓の縦断シナリオ (user32 の CreateWindowExA・DefDlgProcA・ShowWindow・UpdateWindow・IsDialogMessageA・
 * SetFocus と、Static・Button のコントロール)。体験版 2037 (Softpal) は設定のファイルが無ければ、ダイアログの欄 (DLGWINDOWEXTRA) を
 * 持つ自分のクラスのウィンドウを様式 WS_BORDER・拡張の様式 WS_EX_TOPMOST で作り、WM_CREATE で Static・チェックボックス・押しボタンを
 * 作ってフォントと文字とフォーカスを置き、他のメッセージは DefDlgProcA に渡す。見せた後は PeekMessageA を回し続け、
 * IsDialogMessageA の扱わなかったものを TranslateMessage と DispatchMessageA に渡す。同じ順に呼ぶ。
 *
 * - msg・ret: 手続きが受けたメッセージと答え (入れ子の深さをつける)。ハンドルは名前 (win・text・check・ok・null・他は other)、
 *   DC と番地は書かない。アクセシビリティの道具など他のプロセスが送る WM_GETOBJECT と、WM_GETICON の DPI のあるものは書かない。
 * - peek: 取り出したメッセージと、IsDialogMessageA の答え。
 * - 後の様式・長方形・フォーカス・活性のウィンドウ。
 * - row: クライアントの画素。行ごとに色と続く数、前の行と同じなら数だけ。
 * - 押しボタンを BM_CLICK の代わりに WM_COMMAND で終える所は体験版と同じ手続きで、チェックの読み取りと破棄をする。
 */
#include "out.h"
#include "user.h"

typedef struct {
    HWND hwnd;
    HWND after;
    int x;
    int y;
    int cx;
    int cy;
    UINT flags;
} WINDOWPOS;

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

typedef struct {
    DWORD size;
    LONG width;
    LONG height;
    unsigned short planes;
    unsigned short bits;
    DWORD compression;
    DWORD image_size;
    LONG x_per_meter;
    LONG y_per_meter;
    DWORD used;
    DWORD important;
    DWORD colors[1];
} BITMAPINFO1;

IMPORT LRESULT WINAPI DefDlgProcA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI IsDialogMessageA(HWND hwnd, MSG *msg);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HANDLE WINAPI CreateFontIndirectA(const LOGFONTA *font);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const BITMAPINFO1 *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT BOOL WINAPI DeleteDC(HANDLE dc);
IMPORT BOOL WINAPI BitBlt(HANDLE to, int x, int y, int cx, int cy, HANDLE from, int from_x, int from_y, DWORD rop);
IMPORT BOOL WINAPI GdiFlush(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define MARK 1234u
#define CLASS_NAME "SakeBootDlg"
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_GETOBJECT 0x003Du
#define WM_GETICON 0x007Fu
#define WM_SETFONT 0x0030u
#define WM_COMMAND 0x0111u
#define ID_CHECK 10000
#define ID_OK 10001

static HWND window;
static HWND text;
static HWND check;
static HWND ok;
static HANDLE font;
static HICON class_icon;
static int depth;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_window(const char *name, HWND hwnd) {
    put(name);
    put("=");
    put(hwnd == NULL ? "null" : hwnd == window ? "win" : hwnd == text ? "text" : hwnd == check ? "check" : hwnd == ok ? "ok" : "other");
}

static void put_rect(const char *name, const RECT *rect) {
    put(name);
    put("=");
    put_hex((DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
}

static void indent(void) {
    int i;
    for (i = 0; i < depth; i++) {
        put("  ");
    }
}

static void state(const char *name, HWND hwnd) {
    RECT rect;
    GetWindowRect(hwnd, &rect);
    put(name);
    put_value(" style", (DWORD)GetWindowLongA(hwnd, -16));
    put_value(" ex_style", (DWORD)GetWindowLongA(hwnd, -20));
    put_value(" id", (DWORD)GetWindowLongA(hwnd, -12));
    put_value(" visible", (DWORD)IsWindowVisible(hwnd));
    put_value(" font", (HANDLE)SendMessageA(hwnd, 0x0031u, 0, 0) == font);
    put_value(" code", (DWORD)SendMessageA(hwnd, 0x0087u, 0, 0));
    put_rect(" window", &rect);
    GetClientRect(hwnd, &rect);
    put_rect(" client", &rect);
    put("\r\n");
}

static void step(const char *name, DWORD result) {
    DWORD error = GetLastError();
    indent();
    put(name);
    put_value(" result", result);
    put_value(" error", error);
    put("\r\n");
    SetLastError(MARK);
}

static LRESULT build(HWND hwnd) {
    LOGFONTA face = {12, 0, 0, 0, 400, 0, 0, 0, 0x80, 4, 0, 0, 0, "MS Gothic"};
    HINSTANCE instance = (HINSTANCE)GetWindowLongA(hwnd, -6);
    window = hwnd;
    SetLastError(MARK);
    text = CreateWindowExA(0, "STATIC", NULL, 0x50000001u, 0, 10, 300, 40, hwnd, NULL, instance, NULL);
    step("create.text", text != NULL);
    check = CreateWindowExA(0, "BUTTON", NULL, 0x50030003u, 30, 40, 300, 20, hwnd, (HMENU)ID_CHECK, instance, NULL);
    step("create.check", check != NULL);
    ok = CreateWindowExA(0, "BUTTON", NULL, 0x50010000u, 100, 80, 100, 30, hwnd, (HMENU)ID_OK, instance, NULL);
    step("create.ok", ok != NULL);
    font = CreateFontIndirectA(&face);
    step("font", font != NULL);
    step("setfont.text", (DWORD)SendMessageA(text, WM_SETFONT, (WPARAM)font, 0));
    step("setfont.check", (DWORD)SendMessageA(check, WM_SETFONT, (WPARAM)font, 0));
    step("setfont.ok", (DWORD)SendMessageA(ok, WM_SETFONT, (WPARAM)font, 0));
    step("settext.text", (DWORD)SetWindowTextA(text, "Choose the window mode."));
    step("settext.check", (DWORD)SetWindowTextA(check, "Start in full screen."));
    step("settext.ok", (DWORD)SetWindowTextA(ok, "OK"));
    SetLastError(MARK);
    step("setfocus.null", SetFocus(ok) == NULL);
    indent();
    put_window("focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put("\r\n");
    return 0;
}

static LRESULT handle(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_CREATE) {
        return build(hwnd);
    }
    if (msg == WM_DESTROY) {
        indent();
        put_value("checked", (DWORD)SendMessageA(GetDlgItem(hwnd, ID_CHECK), 0x00F0u, 0, 0));
        put("\r\n");
        PostQuitMessage(0);
        DeleteObject(font);
        DestroyWindow(text);
        DestroyWindow(check);
        DestroyWindow(ok);
        return 0;
    }
    if (msg == WM_CLOSE) {
        DestroyWindow(hwnd);
        return 0;
    }
    if (msg == WM_COMMAND) {
        if ((wparam & 0xFFFFu) == ID_OK) {
            SendMessageA(hwnd, WM_CLOSE, 0, 0);
        }
        return 0;
    }
    return DefDlgProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD error = GetLastError();
    if (msg >= 0xC000u || (msg == WM_GETICON && lparam != 0) || msg == WM_GETOBJECT) {
        return DefDlgProcA(hwnd, msg, wparam, lparam);
    }
    indent();
    put_value("msg", msg);
    put_value(" error", error);
    switch (msg) {
    case 0x0006u: /* WM_ACTIVATE */
        put_value(" wparam", wparam);
        put_window(" lparam", (HWND)lparam);
        break;
    case 0x0007u: /* WM_SETFOCUS */
    case 0x0008u: /* WM_KILLFOCUS */
        put_window(" wparam", (HWND)wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    case 0x0111u: /* WM_COMMAND */
    case 0x0210u: /* WM_PARENTNOTIFY */
        put_value(" wparam", wparam);
        put_window(" lparam", (HWND)lparam);
        break;
    case 0x0132u: /* WM_CTLCOLORMSGBOX から WM_CTLCOLORSTATIC */
    case 0x0133u:
    case 0x0134u:
    case 0x0135u:
    case 0x0136u:
    case 0x0137u:
    case 0x0138u:
        put_window(" lparam", (HWND)lparam);
        break;
    case WM_WINDOWPOSCHANGING:
    case WM_WINDOWPOSCHANGED: {
        const WINDOWPOS *pos = (const WINDOWPOS *)lparam;
        put_value(" pos", (DWORD)pos->x);
        put(",");
        put_hex((DWORD)pos->y);
        put(",");
        put_hex((DWORD)pos->cx);
        put(",");
        put_hex((DWORD)pos->cy);
        put_value(" flags", pos->flags);
        put_value(" after", pos->after == NULL ? 0u : pos->after == hwnd ? 1u : pos->after == (HWND)-1 ? 3u : 2u);
        break;
    }
    case WM_NCCALCSIZE:
        put_value(" wparam", wparam);
        put_rect(" rect", (const RECT *)lparam);
        break;
    case 0x001Cu: /* WM_ACTIVATEAPP */
    case 0x0085u: /* WM_NCPAINT */
        put_value(" wparam_low", wparam <= 1 ? wparam : 2u);
        break;
    case 0x0014u: /* WM_ERASEBKGND */
    case 0x000Fu: /* WM_PAINT */
    case 0x0024u: /* WM_GETMINMAXINFO */
    case WM_CREATE:
    case WM_NCCREATE:
        break;
    case 0x0020u: /* WM_SETCURSOR */
        put_window(" wparam", (HWND)wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    default:
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    }
    put("\r\n");
    SetLastError(error);
    depth++;
    result = handle(hwnd, msg, wparam, lparam);
    depth--;
    error = GetLastError();
    indent();
    put_value("ret", msg);
    if (msg >= 0x0132u && msg <= 0x0138u) {
        put_value(" brush", (HANDLE)result == GetStockObject(5) ? 1u : result == 0 ? 0u : 2u);
    } else if (msg == WM_GETICON) {
        put_value(" icon", (HICON)result == class_icon ? 1u : result == 0 ? 0u : 2u);
    } else {
        put_value(" result", (DWORD)result);
    }
    if (msg == WM_NCCALCSIZE) {
        put_rect(" rect", (const RECT *)lparam);
    }
    put_value(" error", error);
    put("\r\n");
    SetLastError(error);
    return result;
}

static int pump(void) {
    MSG msg;
    int i;
    for (i = 0; i < 80 && PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE); i++) {
        BOOL done;
        /* 同じスレッドの IME などの窓へのメッセージ (間隔のたびのもの) は、書かずに流す。 */
        BOOL shown = msg.message < 0xC000u && (msg.hwnd == NULL || msg.hwnd == window || GetParent(msg.hwnd) == window);
        if (shown) {
            indent();
            put_value("peek", msg.message);
            put_window(" to", msg.hwnd);
            put_value(" wparam", msg.wparam);
            put("\r\n");
        }
        depth++;
        SetLastError(MARK);
        done = IsDialogMessageA(window, &msg);
        depth--;
        if (shown) {
            step("isdialog", (DWORD)done);
        }
        if (done) {
            continue;
        }
        if (msg.message == WM_QUIT) {
            return 1;
        }
        TranslateMessage(&msg);
        depth++;
        DispatchMessageA(&msg);
        depth--;
    }
    return 0;
}

static void pixels(HWND hwnd) {
    static DWORD last[400];
    BITMAPINFO1 info = {40, 0, 0, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
    DWORD *bits = NULL;
    RECT rect;
    HANDLE dc = GetDC(hwnd);
    HANDLE memory = CreateCompatibleDC(dc);
    HANDLE bitmap;
    HANDLE old;
    int x;
    int y;
    int same = 0;
    GetClientRect(hwnd, &rect);
    info.width = rect.right;
    info.height = -rect.bottom;
    bitmap = CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0);
    old = SelectObject(memory, bitmap);
    BitBlt(memory, 0, 0, rect.right, rect.bottom, dc, 0, 0, 0x00CC0020u);
    GdiFlush();
    for (y = 0; y <= rect.bottom; y++) {
        const DWORD *row = &bits[y * rect.right];
        int equal = y != 0 && y != rect.bottom;
        for (x = 0; equal && x < rect.right; x++) {
            equal = (row[x] & 0xFFFFFFu) == last[x];
        }
        if (equal) {
            same++;
            continue;
        }
        if (same != 0) {
            put_value("row same", (DWORD)same);
            put("\r\n");
            same = 0;
        }
        if (y == rect.bottom) {
            break;
        }
        put_value("row", (DWORD)y);
        for (x = 0; x < rect.right;) {
            DWORD color = row[x] & 0xFFFFFFu;
            int run = 0;
            while (x < rect.right && (row[x] & 0xFFFFFFu) == color) {
                last[x] = color;
                x++;
                run++;
            }
            put(" ");
            put_hex(color);
            put("*");
            put_hex((DWORD)run);
        }
        put("\r\n");
    }
    SelectObject(memory, old);
    DeleteObject(bitmap);
    DeleteDC(memory);
    ReleaseDC(hwnd, dc);
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND made;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bootdlg: start\r\n");
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 30;
    wc.instance = module;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    class_icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.icon = class_icon;
    wc.background = GetStockObject(5);
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\ncreate:\r\n");
    SetLastError(MARK);
    depth++;
    made = CreateWindowExA(8, CLASS_NAME, CLASS_NAME, 0x00400000u, 40, 40, 300, 150, NULL, NULL, module, NULL);
    depth--;
    step("create", made != NULL && made == window);
    state("made.win", window);
    state("made.text", text);
    state("made.check", check);
    state("made.ok", ok);
    put_window("made focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put("\r\nshow:\r\n");
    SetLastError(MARK);
    depth++;
    i = ShowWindow(window, 5);
    depth--;
    step("show", (DWORD)i);
    put_window("shown focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put_window(" foreground", GetForegroundWindow());
    put("\r\nupdate:\r\n");
    SetLastError(MARK);
    depth++;
    i = UpdateWindow(window);
    depth--;
    step("update", (DWORD)i);
    put("pump:\r\n");
    pump();
    Sleep(300);
    put("pump.later:\r\n");
    pump();
    state("ready.win", window);
    state("ready.text", text);
    state("ready.check", check);
    state("ready.ok", ok);
    put_window("ready focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put("\r\n");
    pixels(window);
    put("click:\r\n");
    SetLastError(MARK);
    depth++;
    SendMessageA(window, WM_COMMAND, ID_OK, (LPARAM)ok);
    depth--;
    step("click", 0);
    put_value("quit", (DWORD)pump());
    put_value(" gone", (DWORD)IsWindow(made));
    put_value(" unregister", (DWORD)UnregisterClassA(CLASS_NAME, module));
    put("\r\nbootdlg: exit\r\n");
    ExitProcess(42);
}
