/*
 * Delphi の TApplication のウィンドウの縦断シナリオ: 吉里吉里2 (Delphi の Forms の TApplication.CreateHandle) と同じ順に
 * user32 を呼ぶ。
 *
 * - GetClassInfoA で、まだ無いクラス "TApplication" を問う (答え、最後のエラー、WNDCLASSA に書いたか)。
 * - 吉里吉里2 と同じ WNDCLASSA (様式 0、アイコン・カーソル・背景・メニュー無し) で登録し、GetClassInfoA で
 *   読み直す (同じ名前、小文字の名前、アトム、別のモジュール)。NULL のモジュールはシステムのクラスを問うので
 *   (sake はシステムのクラスを持たない) 問わない。手続きは渡したものと同じか、名前の
 *   ポインタは渡したものと同じか、モジュールは同じかを書く。
 * - 題名の欄・システムメニュー・最小化のボタンのある隠れたポップアップ (WS_POPUP | WS_CAPTION | WS_CLIPSIBLINGS |
 *   WS_SYSMENU | WS_MINIMIZEBOX) を画面の中央に大きさ 0x0 で作り、届いたメッセージと、長方形・様式を書く。
 * - TApplication.CreateHandle の続き: SetWindowLongA(GWL_WNDPROC)、WM_SETICON・WM_GETICON、SetClassLongA(GCL_HICON)、
 *   GetSystemMenu と DeleteMenu (SC_MAXIMIZE・SC_SIZE・SC_MOVE、MF_BYCOMMAND) と項目の数と ID。アイコンは
 *   IDI_APPLICATION (first) と IDI_WARNING (second) のどちらかを書く。実機は WM_GETICON の ICON_SMALL2 に大きい
 *   アイコンから作った別のハンドルを返し、SetClassLongA の後の GetClassInfoA も別のハンドルを書く (sake は作らない
 *   ので問わない)。
 * - UnregisterClassA の後の GetClassInfoA。
 * - Delphi が登録するクリップボードの形式 (RegisterClipboardFormatA、同じ名前の RegisterWindowMessageA と同じ番号か、
 *   空の名前)。
 * - 吉里吉里2 (Delphi) が起動で問う GetModuleHandleA: import した comctl32・ole32 と、していない borlndmm。
 *
 * ウィンドウの手続きは受け取った全てのメッセージを書き (環境のメッセージは除く)、既定の処理へ渡す。
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef struct {
    POINT reserved;
    POINT max_size;
    POINT max_position;
    POINT min_track;
    POINT max_track;
} MINMAXINFO;

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *wc);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT void WINAPI InitCommonControls(void);
IMPORT int WINAPI StringFromGUID2(const void *guid, unsigned short *text, int size);
IMPORT void *WINAPI GetProcAddress(HINSTANCE module, LPCSTR name);
IMPORT UINT WINAPI RegisterClipboardFormatA(LPCSTR name);
IMPORT UINT WINAPI RegisterWindowMessageA(LPCSTR name);
IMPORT DWORD WINAPI SetClassLongA(HWND hwnd, int index, LONG value);
IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);
IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT BOOL WINAPI DeleteMenu(HMENU menu, UINT position, UINT flags);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);

#define WS_CAPTION 0x00C00000u
#define WS_SYSMENU 0x00080000u
#define WS_MINIMIZEBOX 0x00020000u
#define WS_CLIPSIBLINGS 0x04000000u
#define WS_DELPHI (WS_POPUP | WS_CAPTION | WS_CLIPSIBLINGS | WS_SYSMENU | WS_MINIMIZEBOX)
#define WM_GETMINMAXINFO 0x0024u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define MARK 1234u
#define WM_SETICON 0x0080u
#define WM_GETICON 0x007Fu
#define GCL_HICON (-14)
#define GWL_WNDPROC (-4)
#define SC_SIZE 0xF000u
#define SC_MOVE 0xF010u
#define SC_MAXIMIZE 0xF030u
#define FILLER 0xEEEEEEEEu

static const char CLASS_NAME[] = "TApplication";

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

static void put_point(const char *name, const POINT *point) {
    put(name);
    put("=");
    put_hex((DWORD)point->x);
    put(",");
    put_hex((DWORD)point->y);
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static int environmental(UINT msg) {
    return msg == 0x007Fu || msg >= 0xC000u;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (environmental(msg)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    put("proc");
    put_value(" msg", msg);
    switch (msg) {
    case WM_GETMINMAXINFO: {
        const MINMAXINFO *info = (const MINMAXINFO *)lparam;
        put_point(" max_size", &info->max_size);
        put_point(" max_position", &info->max_position);
        put_point(" min_track", &info->min_track);
        put_point(" max_track", &info->max_track);
        break;
    }
    case WM_NCCREATE:
    case WM_CREATE: {
        const CREATESTRUCTA *cs = (const CREATESTRUCTA *)lparam;
        put_value(" style", (DWORD)cs->style);
        put_value(" ex_style", cs->ex_style);
        put_value(" x", (DWORD)cs->x);
        put_value(" y", (DWORD)cs->y);
        put_value(" cx", (DWORD)cs->cx);
        put_value(" cy", (DWORD)cs->cy);
        break;
    }
    case WM_NCCALCSIZE: {
        RECT *rect = (RECT *)lparam;
        RECT before = *rect;
        put_value(" wparam", wparam);
        put_rect(" rect", &before);
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        put_value(" result", (DWORD)result);
        put_rect(" after", rect);
        put("\r\n");
        return result;
    }
    case WM_SIZE:
    case WM_MOVE:
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    default:
        break;
    }
    put("\r\n");
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static HICON first_icon;
static HICON second_icon;

static void put_icon(const char *name, DWORD value) {
    put(name);
    put(value == 0 ? "=0" : value == (DWORD)first_icon ? "=first" : value == (DWORD)second_icon ? "=second" : "=other");
}

/* 答えのアイコンと最後のエラー。 */
static void icon_answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put_icon(name, value);
    put_value(" error", error);
    put("\r\n");
}

/* システムメニューの項目の数と ID。 */
static void menu_items(const char *name, HMENU menu) {
    int count;
    int i;
    SetLastError(MARK);
    count = GetMenuItemCount(menu);
    put(name);
    put_value(" count", (DWORD)count);
    put_value(" error", GetLastError());
    for (i = 0; i < count && i < 16; i++) {
        put_value(" id", GetMenuItemID(menu, i));
    }
    put("\r\n");
}

static void delete_item(const char *name, HMENU menu, UINT id) {
    BOOL answer;
    SetLastError(MARK);
    answer = DeleteMenu(menu, id, 0);
    put(name);
    put_value(" answer", (DWORD)answer);
    put_value(" error", GetLastError());
    put("\r\n");
}

/* 実行ファイルが import した DLL (comctl32・ole32) と、していない DLL (borlndmm) の GetModuleHandleA。関数は呼ばない。 */
static void *volatile imported[2];

static void imported_modules(void) {
    HINSTANCE module;
    imported[0] = (void *)InitCommonControls;
    imported[1] = (void *)StringFromGUID2;
    line("import.comctl32", imported[0] != 0);
    line("import.ole32", imported[1] != 0);
    SetLastError(MARK);
    module = GetModuleHandleA("borlndmm.dll");
    put_value("module.borlndmm", (DWORD)(module != NULL));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    module = GetModuleHandleA("comctl32.dll");
    put_value("module.comctl32", (DWORD)(module != NULL));
    put_value(" error", GetLastError());
    put_value(" proc", (DWORD)(module != NULL && GetProcAddress(module, "InitCommonControlsEx") != NULL));
    put("\r\n");
    SetLastError(MARK);
    module = GetModuleHandleA("ole32.dll");
    put_value("module.ole32", (DWORD)(module != NULL));
    put_value(" error", GetLastError());
    put("\r\n");
}

/* Delphi の Graphics・Controls が起動で登録するクリップボードの形式。 */
static void clipboard_formats(void) {
    UINT picture;
    UINT again;
    SetLastError(MARK);
    picture = RegisterClipboardFormatA("Delphi Picture");
    put_value("format.high", (DWORD)(picture >= 0xC000u && picture <= 0xFFFFu));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    again = RegisterClipboardFormatA("delphi picture");
    put_value("format.again", (DWORD)(again == picture));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    again = RegisterWindowMessageA("Delphi Picture");
    put_value("format.message", (DWORD)(again == picture));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    again = RegisterClipboardFormatA("Delphi Component");
    put_value("format.other", (DWORD)(again != picture && again >= 0xC000u));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    again = RegisterClipboardFormatA("");
    put_value("format.empty", again);
    put_value(" error", GetLastError());
    put("\r\n");
}

static WNDCLASSA got;
static WNDCLASSA registered;

static void fill(void) {
    DWORD *words = (DWORD *)&got;
    DWORD i;
    for (i = 0; i < sizeof(got) / 4; i++) {
        words[i] = FILLER;
    }
}

/* GetClassInfoA の答えと最後のエラーと、書いた WNDCLASSA。 */
static void info(const char *name, HINSTANCE instance, LPCSTR class_name) {
    BOOL answer;
    fill();
    SetLastError(MARK);
    answer = GetClassInfoA(instance, class_name, &got);
    put(name);
    put_value(" answer.atom", (DWORD)(answer >= 0xC000 && answer <= 0xFFFF));
    put_value(" answer.true", (DWORD)(answer == TRUE));
    put_value(" error", GetLastError());
    put("\r\n");
    put(name);
    put_value(" style", got.style);
    put(got.proc == registered.proc ? " proc=same" : (DWORD)got.proc == FILLER ? " proc=unwritten" : " proc=other");
    put_value(" class_extra", (DWORD)got.class_extra);
    put_value(" window_extra", (DWORD)got.window_extra);
    put(got.instance == registered.instance ? " instance=same" : (DWORD)got.instance == FILLER ? " instance=unwritten" : got.instance == instance ? " instance=asked" : " instance=other");
    put(got.icon == registered.icon ? " icon=same" : (DWORD)got.icon == FILLER ? " icon=unwritten" : " icon=other");
    put_value(" cursor", (DWORD)got.cursor);
    put_value(" background", (DWORD)got.background);
    put_value(" menu_name", (DWORD)got.menu_name);
    put(got.class_name == class_name ? " class_name=asked" : got.class_name == registered.class_name ? " class_name=registered" : (DWORD)got.class_name == FILLER ? " class_name=unwritten" : " class_name=other");
    put("\r\n");
}

static void rects(const char *name, HWND window) {
    RECT frame;
    RECT client;
    put(name);
    put_value(" window.ok", (DWORD)GetWindowRect(window, &frame));
    put_value(" client.ok", (DWORD)GetClientRect(window, &client));
    put_rect(" window", &frame);
    put_rect(" client", &client);
    put("\r\n");
    put(name);
    put_value(" style", (DWORD)GetWindowLongA(window, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(window, GWL_EXSTYLE));
    put_value(" visible", (DWORD)IsWindowVisible(window));
    put("\r\n");
}

void entry(void) {
    HINSTANCE instance;
    HWND window;
    ATOM atom;
    int cx;
    int cy;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("delphiapp: start\r\n");
    instance = GetModuleHandleA(NULL);
    /* 吉里吉里2 は画面の大きさを先に (起動の途中で) 問うている。 */
    cx = GetSystemMetrics(0);
    cy = GetSystemMetrics(1);

    registered.style = 0;
    registered.proc = proc;
    registered.class_extra = 0;
    registered.window_extra = 0;
    registered.instance = instance;
    first_icon = LoadIconA(NULL, (LPCSTR)32512);
    second_icon = LoadIconA(NULL, (LPCSTR)32515);
    registered.icon = NULL;
    registered.cursor = NULL;
    registered.background = NULL;
    registered.menu_name = NULL;
    registered.class_name = CLASS_NAME;

    info("missing", instance, "TApplication");
    atom = RegisterClassA(&registered);
    line("class.ok", atom >= 0xC000u);
    info("found", instance, "TApplication");
    info("lower", instance, "tapplication");
    info("atom", instance, (LPCSTR)(DWORD)atom);
    info("other_instance", GetModuleHandleA("kernel32.dll"), "TApplication");

    put("create: begin\r\n");
    SetLastError(MARK);
    window = CreateWindowExA(0, CLASS_NAME, "krkr", WS_DELPHI, cx / 2, cy / 2, 0, 0, NULL, NULL, instance, NULL);
    put("create: end\r\n");
    line("create.ok", window != NULL);
    rects("app", window);

    /* Delphi の TApplication.CreateHandle の続き: 手続きを替え、アイコンを替え、システムメニューの項目を消す。 */
    SetLastError(MARK);
    put(GetWindowLongA(window, GWL_WNDPROC) == (LONG)proc ? "wndproc.before=class" : "wndproc.before=other");
    put("\r\n");
    SetLastError(MARK);
    put((WNDPROC)SetWindowLongA(window, GWL_WNDPROC, (LONG)proc) == proc ? "wndproc.set=class" : "wndproc.set=other");
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    icon_answer("geticon.big.before", (DWORD)SendMessageA(window, WM_GETICON, 1, 0));
    SetLastError(MARK);
    icon_answer("seticon.big", (DWORD)SendMessageA(window, WM_SETICON, 1, (LPARAM)second_icon));
    SetLastError(MARK);
    icon_answer("seticon.big.again", (DWORD)SendMessageA(window, WM_SETICON, 1, (LPARAM)second_icon));
    SetLastError(MARK);
    icon_answer("geticon.big", (DWORD)SendMessageA(window, WM_GETICON, 1, 0));
    SetLastError(MARK);
    icon_answer("geticon.small", (DWORD)SendMessageA(window, WM_GETICON, 0, 0));
    SetLastError(MARK);
    icon_answer("classicon.get", GetClassLongA(window, GCL_HICON));
    SetLastError(MARK);
    icon_answer("classicon.set", SetClassLongA(window, GCL_HICON, (LONG)second_icon));
    SetLastError(MARK);
    icon_answer("classicon.after", GetClassLongA(window, GCL_HICON));
    {
        HMENU menu;
        SetLastError(MARK);
        menu = GetSystemMenu(window, FALSE);
        put_value("sysmenu.ok", (DWORD)(menu != NULL));
        put_value(" error", GetLastError());
        put("\r\n");
        put_value("sysmenu.again", (DWORD)(GetSystemMenu(window, FALSE) == menu));
        put("\r\n");
        menu_items("sysmenu.items", menu);
        delete_item("delete.maximize", menu, SC_MAXIMIZE);
        delete_item("delete.size", menu, SC_SIZE);
        delete_item("delete.move", menu, SC_MOVE);
        delete_item("delete.move.again", menu, SC_MOVE);
        menu_items("sysmenu.after", menu);
    }
    put("destroy: begin\r\n");
    line("destroy", (DWORD)DestroyWindow(window));

    SetLastError(MARK);
    put_value("unregister", (DWORD)UnregisterClassA(CLASS_NAME, instance));
    put_value(" error", GetLastError());
    put("\r\n");
    info("gone", instance, "TApplication");
    imported_modules();
    clipboard_formats();
    put("delphiapp: exit\r\n");
    ExitProcess(42);
}
