/*
 * メニューの追跡のシナリオ。メニューの行の項目を SendInput のマウスで押して開き、キーかマウスで選ぶ・取り消すときと、
 * TrackPopupMenu のときに、持ち主の窓の手続きが受けるメッセージを順に書く。追跡の中の入力は、WM_ENTERIDLE のたびに
 * 一つずつ送る。
 */
#include "out.h"
#include "input.h"

#define CLASS_NAME "SakeMenuTrack"
#define MF_STRING 0x0000u
#define MF_POPUP 0x0010u
#define MF_SEPARATOR 0x0800u
#define TPM_RETURNCMD 0x0100u
#define VK_RETURN 0x0Du
#define VK_ESCAPE 0x1Bu
#define VK_DOWN 0x28u
#define VK_UP 0x26u
#define VK_LEFT 0x25u
#define MF_GRAYED 0x0001u
#define ID_UPDATE 104u
#define TPM_NONOTIFY 0x0080u
#define TPM_RIGHTALIGN 0x0008u
#define TPM_BOTTOMALIGN 0x0020u
#define VK_RIGHT 0x27u
#define VK_MENU 0x12u
#define ID_OPEN 101u
#define ID_EXIT 102u
#define ID_ABOUT 103u

IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT BOOL WINAPI GetMenuItemRect(HWND hwnd, HMENU menu, UINT item, RECT *rect);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int count);
IMPORT BOOL WINAPI TrackPopupMenu(HMENU menu, UINT flags, int x, int y, int reserved, HWND owner, const RECT *rect);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

static HWND window;
static HMENU bar;
static HMENU file;
static HMENU help;
static HMENU context;
static HMENU more;
static HMENU nested;
static const char *script;
static int step;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_menu(HMENU menu) {
    put(menu == NULL ? "null" : menu == bar ? "bar" : menu == file ? "file" : menu == help ? "help" : menu == context ? "context" : menu == more ? "more" : menu == nested ? "nested" : "other");
}

static void put_rect(const RECT *rect) {
    RECT own;
    GetWindowRect(window, &own);
    put_value(" left", (DWORD)(rect->left - own.left));
    put_value(" top", (DWORD)(rect->top - own.top));
    put_value(" right", (DWORD)(rect->right - own.left));
    put_value(" bottom", (DWORD)(rect->bottom - own.top));
}

static void key(WORD vk) {
    static INPUT inputs[2];
    inputs[0].type = INPUT_KEYBOARD;
    inputs[0].u.ki.vk = vk;
    inputs[0].u.ki.scan = 0;
    inputs[0].u.ki.flags = 0;
    inputs[1] = inputs[0];
    inputs[1].u.ki.flags = KEYEVENTF_KEYUP;
    SendInput(2, inputs, sizeof(INPUT));
}

static void click_item(HWND owner, HMENU menu, UINT position) {
    static INPUT inputs[2];
    RECT rect;
    BOOL found = GetMenuItemRect(owner, menu, position, &rect);
    put_value(" item", (DWORD)found);
    if (!found) {
        return;
    }
    put_rect(&rect);
    SetCursorPos((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
    inputs[0].type = INPUT_MOUSE;
    inputs[0].u.mi.flags = MOUSEEVENTF_LEFTDOWN;
    inputs[1] = inputs[0];
    inputs[1].u.mi.flags = MOUSEEVENTF_LEFTUP;
    SendInput(2, inputs, sizeof(INPUT));
}

static void hover(HWND owner, HMENU menu, UINT position) {
    RECT rect;
    if (GetMenuItemRect(owner, menu, position, &rect)) {
        SetCursorPos((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
    }
}

/* 追跡の中で、台本の次の一文字の入力を送る。 */
static void act(HWND menu_window) {
    char name[16];
    RECT rect;
    char next = script[step];
    name[0] = 0;
    GetClassNameA(menu_window, name, sizeof name);
    GetWindowRect(menu_window, &rect);
    if (menu_window == NULL) {
        put("idle bar");
    } else {
        put("idle class=");
        put(name);
        put_rect(&rect);
    }
    if (next != 0) {
        step++;
    }
    if (next == 'd') {
        put(" do=down");
        key(VK_DOWN);
    } else if (next == 'r') {
        put(" do=right");
        key(VK_RIGHT);
    } else if (next == 'u') {
        put(" do=up");
        key(VK_UP);
    } else if (next == 'l') {
        put(" do=left");
        key(VK_LEFT);
    } else if (next == 'm') {
        put(" do=letter x");
        key('X');
    } else if (next == 'q') {
        put(" do=letter q");
        key('Q');
    } else if (next == 'g') {
        put(" do=click gray");
        click_item(NULL, help, 1);
    } else if (next == 'w') {
        put(" do=wait");
    } else if (next == 'c') {
        put(" do=click more1");
        click_item(NULL, more, 1);
    } else if (next == 's') {
        put(" do=hover more1");
        hover(NULL, more, 1);
    } else if (next == 'n') {
        put(" do=hover bar1");
        hover(window, bar, 1);
    } else if (next == 'b') {
        put(" do=click bar0");
        click_item(window, bar, 0);
    } else if (next == 'f') {
        put(" do=letter h");
        key('H');
    } else if (next == 'e') {
        put(" do=return");
        key(VK_RETURN);
    } else if (next == 'x') {
        put(" do=escape");
        key(VK_ESCAPE);
    } else if (next == '2') {
        put(" do=click2 file");
        click_item(NULL, file, 1);
    } else if (next == 'h') {
        put(" do=hover file0");
        {
            RECT item;
            if (GetMenuItemRect(NULL, file, 0, &item)) {
                SetCursorPos((item.left + item.right) / 2, (item.top + item.bottom) / 2);
            }
        }
    } else if (next == 'o') {
        put(" do=click outside");
        {
            static INPUT inputs[2];
            RECT own;
            GetWindowRect(window, &own);
            SetCursorPos(own.right - 30, own.bottom - 30);
            inputs[0].type = INPUT_MOUSE;
            inputs[0].u.mi.flags = MOUSEEVENTF_LEFTDOWN;
            inputs[1] = inputs[0];
            inputs[1].u.mi.flags = MOUSEEVENTF_LEFTUP;
            SendInput(2, inputs, sizeof(INPUT));
        }
    }
    put("\r\n");
}

/* 窓を出し終えて、届くメッセージを記録し始めた。 */
static BOOL shown;
/* Alt のキーのメッセージの lParam も書く。 */
static BOOL alt_keys;
/* 手続きが WM_SYSKEYDOWN を DefWindowProc に渡さない。 */
static BOOL swallow;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    switch (msg) {
    case 0x0121u: /* WM_ENTERIDLE */
        if (wparam == 2u) {
            act((HWND)lparam);
        }
        return 0;
    case 0x0113u: /* WM_TIMER */
        put("stuck\r\n");
        ExitProcess(1);
    case 0x0116u: /* WM_INITMENU */
    case 0x0117u: /* WM_INITMENUPOPUP */
    case 0x0125u: /* WM_UNINITMENUPOPUP */
        put_value("msg", msg);
        put(" menu=");
        put_menu((HMENU)wparam);
        put_value(" lparam", (DWORD)lparam);
        put("\r\n");
        break;
    case 0x011Fu: /* WM_MENUSELECT */
        put_value("msg", msg);
        put_value(" wparam", wparam);
        put(" menu=");
        put_menu((HMENU)lparam);
        put("\r\n");
        break;
    case 0x001Fu: /* WM_CANCELMODE */
    case 0x0111u: /* WM_COMMAND */
    case 0x0112u: /* WM_SYSCOMMAND */
    case 0x0120u: /* WM_MENUCHAR */
    case 0x0211u: /* WM_ENTERMENULOOP */
    case 0x0212u: /* WM_EXITMENULOOP */
    case 0x0215u: /* WM_CAPTURECHANGED */
    case 0x0006u: /* WM_ACTIVATE */
    case 0x0007u: /* WM_SETFOCUS */
    case 0x0008u: /* WM_KILLFOCUS */
    case 0x0086u: /* WM_NCACTIVATE */
    case 0x0100u: /* WM_KEYDOWN */
    case 0x0101u: /* WM_KEYUP */
    case 0x0104u: /* WM_SYSKEYDOWN */
    case 0x0105u: /* WM_SYSKEYUP */
    case 0x0106u: /* WM_SYSCHAR */
    case 0x0201u: /* WM_LBUTTONDOWN */
    case 0x0202u: /* WM_LBUTTONUP */
    case 0x00A1u: /* WM_NCLBUTTONDOWN */
        if (!shown) {
            break;
        }
        put_value("msg", msg);
        put_value(" wparam", msg == 0x0215u || msg == 0x0007u || msg == 0x0008u || msg == 0x0006u ? (wparam != 0 ? 1u : 0u) : wparam);
        put_value(" capture", GetForegroundWindow() == window ? 1u : 0u);
        if (alt_keys && (msg == 0x0104u || msg == 0x0105u)) {
            put_value(" lparam", (DWORD)lparam);
        }
        put("\r\n");
        if (swallow && msg == 0x0104u) {
            return 0;
        }
        break;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void pump(void) {
    MSG msg;
    int quiet = 0;
    while (quiet < 5) {
        if (PeekMessageA(&msg, NULL, 0, 0, 1u)) {
            if (msg.message == 0x0104u || msg.message == 0x0105u) {
                put_value("translate", (DWORD)TranslateMessage(&msg));
                put("\r\n");
            }
            DispatchMessageA(&msg);
            quiet = 0;
        } else {
            Sleep(40);
            quiet++;
        }
    }
}

/* 台本 `actions` で、メニューの行の `position` の項目をマウスで押す。 */
static void scenario(const char *name, UINT position, const char *actions) {
    /* 前のクリックから二度押しの時間より後に押す (近いと WM_NCLBUTTONDBLCLK になり、時間で記録が変わる)。 */
    Sleep(700);
    put("== ");
    put(name);
    script = actions;
    step = 0;
    SetTimer(window, 1, 5000, NULL);
    click_item(window, bar, position);
    put("\r\n");
    pump();
    KillTimer(window, 1);
}

/* Alt を押して離し、台本 `actions` で追跡の中の入力を送る。 */
static void alt(const char *name, const char *actions) {
    Sleep(700);
    put("== ");
    put(name);
    put("\r\n");
    script = actions;
    step = 0;
    SetTimer(window, 1, 5000, NULL);
    key(VK_MENU);
    pump();
    KillTimer(window, 1);
}

/* メニューの行の四隅の近くの当たり。 */
static void hits(void) {
    RECT own;
    POINT client = {0, 0};
    int i;
    GetWindowRect(window, &own);
    ClientToScreen(window, &client);
    put("== hit\r\n");
    for (i = 0; i < 4; i++) {
        LONG x = i & 1 ? own.right - 9 : own.left + 8;
        LONG y = i & 2 ? client.y - 20 : client.y - 1;
        put_value("hit", (DWORD)SendMessageA(window, 0x0084u, 0, (LPARAM)(((DWORD)y << 16) | ((DWORD)x & 0xFFFFu))));
        put("\r\n");
    }
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menubar: start\r\n");
    take_last_input();
    SetCursorPos(900, 700);
    wc.proc = proc;
    wc.instance = module;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(0);
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    bar = CreateMenu();
    file = CreatePopupMenu();
    help = CreatePopupMenu();
    context = CreatePopupMenu();
    AppendMenuA(file, MF_STRING, ID_OPEN, "&Open");
    AppendMenuA(file, MF_STRING, ID_EXIT, "E&xit");
    AppendMenuA(help, MF_STRING, ID_ABOUT, "&About");
    AppendMenuA(help, MF_GRAYED, ID_UPDATE, "&Update");
    AppendMenuA(bar, MF_POPUP, (UINT_PTR)file, "&File");
    AppendMenuA(bar, MF_POPUP, (UINT_PTR)help, "&Help");
    more = CreatePopupMenu();
    nested = CreatePopupMenu();
    AppendMenuA(nested, MF_STRING, 201u, "&One");
    AppendMenuA(nested, MF_STRING, 202u, "&Two");
    AppendMenuA(more, MF_STRING, 203u, "&First");
    AppendMenuA(more, MF_POPUP, (UINT_PTR)nested, "&Sub");
    AppendMenuA(more, MF_STRING, 204u, "&Last");
    AppendMenuA(bar, MF_POPUP, (UINT_PTR)more, "&More");
    AppendMenuA(bar, MF_STRING, 205u, "&Go");
    AppendMenuA(context, MF_STRING, ID_OPEN, "Open");
    AppendMenuA(context, MF_SEPARATOR, 0, NULL);
    AppendMenuA(context, MF_STRING, ID_EXIT, "Exit");
    window = CreateWindowExA(8, CLASS_NAME, "Menu", 0x00CF0000u, 40, 40, 420, 240, NULL, bar, module, NULL);
    ShowWindow(window, 10); /* SW_SHOWDEFAULT (アプリの WinMain の nCmdShow) */
    SetForegroundWindow(window);
    UpdateWindow(window);
    pump();
    /* 出すときの活性化の順は、起こしたプロセスがその時に前面かで変わる (メニューの動きではない) ので、ここから記録する。 */
    shown = TRUE;
    put("== shown\r\n");
    hits();
    scenario("bar.keys", 0, "de");
    scenario("bar.mouse", 0, "2");
    scenario("bar.escape", 0, "dxx");
    scenario("bar.other", 0, "rde");
    scenario("bar.hover", 0, "hxx");
    scenario("bar.letter", 0, "m");
    scenario("bar.badletter", 0, "qxx");
    scenario("bar.gray.keys", 1, "dde");
    scenario("bar.gray.click", 1, "gxx");
    scenario("bar.enter.none", 0, "exx");
    scenario("bar.reclick", 0, "bxx");
    scenario("bar.across", 0, "nxx");
    scenario("sub.keys", 2, "ddrde");
    scenario("sub.enter", 2, "ddee");
    scenario("sub.left", 2, "ddrlxx");
    scenario("sub.escape", 2, "ddrxxx");
    scenario("bar.command", 3, "xx");
    alt_keys = TRUE;
    alt("alt.keys", "de");
    alt("alt.enter", "exx");
    alt("alt.up", "uxx");
    alt("alt.escape", "x");
    alt("alt.right", "rrrx");
    alt("alt.letter", "fxx");
    alt("alt.badletter", "q");
    swallow = TRUE;
    alt("alt.swallowed", "");
    swallow = FALSE;
    leave_keyboard_last();
    put("menubar: end\r\n");
    ExitProcess(42);
}
