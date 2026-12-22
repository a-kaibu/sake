/*
 * 自分のクラスのダイアログの上のコントロールへ届くメッセージ・様式・画素を、ボタンの手続きを差し替えて書く。
 * guest/ctlinput.c は窓の手続きだけを見るので、IsDialogMessageA がコントロールへ問うもの (WM_GETDLGCODE・BM_SETSTYLE) と、
 * フォーカスで既定に替わった押しボタンの絵は、ここで確かめる。
 *
 * - msg・ret: 窓かコントロールの手続きが受けたメッセージと答え (字下げは入れ子)。
 * - peek・isdialog: 取り出したメッセージと、IsDialogMessageA の答え。
 * - order: 書かずに取り出したメッセージの番号の順。SetCursorPos の動きは、直ぐ後のボタンと描き直しより遅れて届く。実機では
 *   動きを作る前にスレッドが止められると動きが先に届くので、遅れて届くまで (ORDER_TRIES 回まで) 測り直し、最後に見た順を書く。
 * - WM_IME_NOTIFY は、IME の補助の窓の都合で実行ごとに届いたり届かなかったりするので書かない。
 * - draw: 子の長方形の画素。行ごとに色と続く数、前の行と同じなら = だけ。前に書いた絵と同じなら same。
 */
#define WM_IME_NOTIFY 0x0282u
#define OUT_HELD 0x40000u
#include "out.h"
#include "input.h"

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
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetCapture(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HANDLE WINAPI CreateFontIndirectA(const LOGFONTA *font);
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const BITMAPINFO1 *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI BitBlt(HANDLE to, int x, int y, int cx, int cy, HANDLE from, int from_x, int from_y, DWORD rop);
IMPORT BOOL WINAPI GdiFlush(void);

#define MARK 1234u
#define CLASS_NAME "SakeDlgSpy"
#define ID_CHECK 10000
#define ID_OK 10001
#define ID_QUIT 2
#define ID_MORE 10002
#define GWL_WNDPROC (-4)
#define GWL_STYLE (-16)
#define WIDTH 300
#define HEIGHT 150

static HWND window;
static HWND text;
static HWND check;
static HWND ok;
static HWND quit;
static HWND more;
static int depth;
/* 受けたメッセージを書かない間。 */
static int quiet;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_window(const char *name, HWND hwnd) {
    put(name);
    put("=");
    put(hwnd == NULL ? "null" : hwnd == window ? "win" : hwnd == text ? "text" : hwnd == check ? "check" : hwnd == ok ? "ok" : hwnd == quit ? "quit" : hwnd == more ? "more" : "other");
}

/* 書く前の出来事。書く時間で動きと描き直しの順が変わるので、列が空になるまで溜める。 */
typedef enum { SENT, RETURNED, PEEKED, HANDLED } KIND;

typedef struct {
    KIND kind;
    int depth;
    UINT msg;
    HWND hwnd;
    DWORD error;
    WPARAM wparam;
    LPARAM lparam;
} EVENT;

static EVENT events[0x200];
static int event_count;

static void note(KIND kind, UINT msg, HWND hwnd, DWORD error, WPARAM wparam, LPARAM lparam) {
    EVENT *event = &events[event_count++];
    event->kind = kind;
    event->depth = depth;
    event->msg = msg;
    event->hwnd = hwnd;
    event->error = error;
    event->wparam = wparam;
    event->lparam = lparam;
}

static void indent(int count) {
    int i;
    for (i = 0; i < count; i++) {
        put("  ");
    }
}

/* 引数を、ウィンドウを指すもの・ポインタ・値に分けて書く。 */
static void put_args(UINT msg, WPARAM wparam, LPARAM lparam) {
    switch (msg) {
    case 0x0020u: /* WM_SETCURSOR */
    case 0x0021u: /* WM_MOUSEACTIVATE */
        put_window(" wparam", (HWND)wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    case 0x0007u: /* WM_SETFOCUS */
    case 0x0008u: /* WM_KILLFOCUS */
        put_window(" wparam", (HWND)wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    case 0x0006u: /* WM_ACTIVATE */
    case 0x0086u: /* WM_NCACTIVATE */
    case 0x0111u: /* WM_COMMAND */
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
    case 0x0046u: /* WM_WINDOWPOSCHANGING */
    case 0x0047u: /* WM_WINDOWPOSCHANGED */
        put_value(" flags", wparam);
        put_value(" after", (DWORD)lparam);
        break;
    case 0x001Cu: /* WM_ACTIVATEAPP */
    case 0x0085u: /* WM_NCPAINT */
        put_value(" wparam_low", wparam <= 1 ? wparam : 2u);
        break;
    case 0x0014u: /* WM_ERASEBKGND */
        break;
    case 0x0087u: /* WM_GETDLGCODE */
        put_value(" wparam", wparam);
        put_value(" with_message", lparam != 0);
        break;
    case 0x0215u: /* WM_CAPTURECHANGED */
    case 0x0028u: /* WM_NEXTDLGCTL */
        put_value(" wparam", wparam);
        put_window(" lparam", (HWND)lparam);
        break;
    default:
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    }
}

/* 溜めた出来事を書く。 */
static void put_events(void) {
    int i;
    for (i = 0; i < event_count; i++) {
        const EVENT *event = &events[i];
        indent(event->depth);
        switch (event->kind) {
        case SENT:
            put_value("msg", event->msg);
            put_window(" to", event->hwnd);
            put_value(" error", event->error);
            put_args(event->msg, event->wparam, event->lparam);
            break;
        case RETURNED:
            put_value("ret", event->msg);
            put_value(" result", (DWORD)event->lparam);
            put_value(" error", event->error);
            break;
        case PEEKED:
            put_value("peek", event->msg);
            put_window(" to", event->hwnd);
            put_value(" wparam", event->wparam);
            put_value(" lparam", (DWORD)event->lparam);
            break;
        case HANDLED:
            put_value("isdialog", (DWORD)event->lparam);
            put_value(" error", event->error);
            break;
        }
        put("\r\n");
    }
    event_count = 0;
}

/* 差し替える前のボタンと Static の手続き。 */
static WNDPROC old_button;
static WNDPROC old_static;

static LRESULT pass(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (window != NULL && hwnd == text) {
        return CallWindowProcA(old_static, hwnd, msg, wparam, lparam);
    }
    if (window != NULL && hwnd != window) {
        return CallWindowProcA(old_button, hwnd, msg, wparam, lparam);
    }
    return DefDlgProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD error = GetLastError();
    if (window == NULL || quiet || msg >= 0xC000u || (msg == 0x007Fu && lparam != 0) || msg == 0x003Du || msg == WM_IME_NOTIFY) {
        return pass(hwnd, msg, wparam, lparam);
    }
    if (msg == 0x0046u || msg == 0x0047u) {
        /* WINDOWPOS は戻ると消えるので、書く値を先に写す。 */
        const WINDOWPOS *pos = (const WINDOWPOS *)lparam;
        note(SENT, msg, hwnd, error, pos->flags, pos->insert_after == NULL ? 0 : pos->insert_after == window ? 1 : 2);
    } else {
        note(SENT, msg, hwnd, error, wparam, lparam);
    }
    SetLastError(error);
    depth++;
    result = msg == 0x0111u && hwnd == window ? 0 : pass(hwnd, msg, wparam, lparam);
    depth--;
    error = GetLastError();
    if (msg < 0x0132u || msg > 0x0138u) {
        note(RETURNED, msg, hwnd, error, 0, result);
    }
    SetLastError(error);
    return result;
}

static void put_dec(int value) {
    char digits[12];
    int at = 11;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(&digits[at]);
}

static void put_color(DWORD color) {
    switch (color) {
    case 0xF0F0F0u:
        put(".");
        break;
    case 0:
        put("#");
        break;
    case 0xFFFFFFu:
        put("W");
        break;
    case 0xE3E3E3u:
        put("l");
        break;
    case 0xA0A0A0u:
        put("s");
        break;
    case 0x696969u:
        put("d");
        break;
    case 0x646464u:
        put("f");
        break;
    default:
        put("?");
        put_hex(color);
        break;
    }
}

/* クライアントの画素の写しと、子ごとの前に書いた絵。 */
static DWORD *bits;
static DWORD drawn[4][WIDTH * HEIGHT];
static int seen[4];

/* 子 index の長方形 (x, y, cx, cy) の画素を書く。 */
static void draw(int index, const char *name, int x0, int y0, int cx, int cy) {
    int x;
    int y;
    int same = seen[index];
    seen[index] = 1;
    for (y = 0; y < cy; y++) {
        const DWORD *from = &bits[(y0 + y) * WIDTH + x0];
        DWORD *to = &drawn[index][y * cx];
        const DWORD *end = from + cx;
        for (; from != end; from++, to++) {
            if (((*from ^ *to) & 0xFFFFFFu) != 0) {
                same = 0;
                *to = *from & 0xFFFFFFu;
            }
        }
    }
    put("  draw ");
    put(name);
    put(same ? " same\r\n" : "\r\n");
    for (y = 0; !same && y < cy; y++) {
        const DWORD *row = &drawn[index][y * cx];
        int equal = y != 0;
        for (x = 0; equal && x < cx; x++) {
            equal = row[x] == drawn[index][(y - 1) * cx + x];
        }
        if (equal) {
            put("=\r\n");
            continue;
        }
        for (x = 0; x < cx;) {
            DWORD color = row[x];
            int run = 0;
            while (x < cx && row[x] == color) {
                x++;
                run++;
            }
            put_color(color);
            put_dec(run);
            put(" ");
        }
        put("\r\n");
    }
}

/* 子の様式と画素。 */
static void look(void) {
    static HANDLE memory;
    HANDLE dc = GetDC(window);
    if (memory == NULL) {
        BITMAPINFO1 info = {40, WIDTH, -HEIGHT, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
        memory = CreateCompatibleDC(dc);
        SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    }
    BitBlt(memory, 0, 0, WIDTH, HEIGHT, dc, 0, 0, 0x00CC0020u);
    GdiFlush();
    ReleaseDC(window, dc);
    put_value("  style check", (DWORD)GetWindowLongA(check, GWL_STYLE));
    put_value(" ok", (DWORD)GetWindowLongA(ok, GWL_STYLE));
    put_value(" quit", (DWORD)GetWindowLongA(quit, GWL_STYLE));
    put("\r\n");
    draw(0, "check", 30, 40, 100, 20);
    draw(1, "ok", 20, 80, 60, 24);
    draw(2, "quit", 101, 80, 61, 25);
    draw(3, "more", 180, 40, 100, 20);
}

static void state(const char *name) {
    put(name);
    put_value(" check_state", (DWORD)CallWindowProcA(old_button, check, 0x00F2u, 0, 0));
    put_value(" ok_state", (DWORD)CallWindowProcA(old_button, ok, 0x00F2u, 0, 0));
    put_value(" quit_state", (DWORD)CallWindowProcA(old_button, quit, 0x00F2u, 0, 0));
    put_value(" more_state", (DWORD)CallWindowProcA(old_button, more, 0x00F2u, 0, 0));
    put_window(" focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put_window(" foreground", GetForegroundWindow());
    put_window(" capture", GetCapture());
    put("\r\n");
}

/* 列が空になるまで、間を空けて三度確かめながら回す。 */
static void pump(const char *name) {
    static MSG last;
    MSG msg;
    int idle = 0;
    put_events();
    put(name);
    put(":\r\n");
    depth = 1;
    last.message = 0;
    while (idle < 3) {
        BOOL done;
        SetLastError(MARK);
        if (!PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            idle++;
            Sleep(40);
            continue;
        }
        if (msg.message >= 0xC000u || (msg.hwnd != NULL && msg.hwnd != window && msg.hwnd != text && msg.hwnd != check && msg.hwnd != ok && msg.hwnd != quit && msg.hwnd != more)) {
            DispatchMessageA(&msg);
            continue;
        }
        if (msg.message != 0x0200u || last.message != 0x0200u || last.hwnd != msg.hwnd || last.lparam != msg.lparam) {
            note(PEEKED, msg.message, msg.hwnd, 0, msg.wparam, msg.lparam);
        }
        last = msg;
        SetLastError(MARK);
        depth++;
        done = IsDialogMessageA(window, &msg);
        depth--;
        if (msg.message != 0x0200u) {
            note(HANDLED, msg.message, msg.hwnd, GetLastError(), 0, done);
        }
        if (!done) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
    }
    depth = 0;
    put_events();
    state("  now");
    look();
}

static void at(int x, int y);
static void mouse(DWORD flags);

#define ORDER_TRIES 16

/* カーソルを移した直ぐ後にボタンを押し、描き直しを求めて取り出し、順を seen_messages に入れて数を返す。ボタンは押したまま戻る。 */
static int press_order(UINT seen_messages[8]) {
    int count = 0;
    int idle = 0;
    MSG msg;
    at(5, 120);
    mouse(MOUSEEVENTF_LEFTDOWN);
    InvalidateRect(check, NULL, FALSE);
    while (idle < 3) {
        if (!PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            idle++;
            Sleep(40);
            continue;
        }
        if ((msg.hwnd == window || msg.hwnd == check) && msg.message < 0xC000u && count < 8) {
            seen_messages[count++] = msg.message;
        }
        if (msg.message == 0x000Fu || msg.message >= 0xC000u) {
            DispatchMessageA(&msg);
        }
    }
    return count;
}

/* 取り出す順を書く。取り出す間は何も書かない。 */
static void order(void) {
    UINT seen_messages[8];
    int count;
    int tries = 1;
    int i;
    quiet = 1;
    count = press_order(seen_messages);
    while (count > 0 && seen_messages[count - 1] != 0x0200u && tries < ORDER_TRIES) {
        MSG msg;
        mouse(MOUSEEVENTF_LEFTUP);
        at(110, 90);
        /* 次の押しが二度押しにならない間を空ける。 */
        Sleep(600);
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            if (msg.message == 0x000Fu || msg.message >= 0xC000u) {
                DispatchMessageA(&msg);
            }
        }
        count = press_order(seen_messages);
        tries++;
    }
    quiet = 0;
    put("order");
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(seen_messages[i]);
    }
    put("\r\n");
    mouse(MOUSEEVENTF_LEFTUP);
    pump("order.up");
}

static void mouse(DWORD flags) {
    static INPUT input;
    input.type = INPUT_MOUSE;
    input.u.mi.flags = flags;
    SendInput(1, &input, sizeof(INPUT));
}

/* ウィンドウのクライアントの点 (x, y) へカーソルを移す。 */
static void at(int x, int y) {
    SetCursorPos(40 + 8 + x, 40 + 31 + y);
}

static void key_event(WORD vk, WORD scan, DWORD flags) {
    static INPUT input;
    input.type = INPUT_KEYBOARD;
    input.u.ki.vk = vk;
    input.u.ki.scan = scan;
    input.u.ki.flags = flags;
    SendInput(1, &input, sizeof(INPUT));
}

static void key_down(WORD vk, WORD scan) {
    key_event(vk, scan, 0);
}

static void key_up(WORD vk, WORD scan) {
    key_event(vk, scan, KEYEVENTF_KEYUP);
}

static void key(WORD vk, WORD scan) {
    key_down(vk, scan);
    key_up(vk, scan);
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    LOGFONTA face = {12, 0, 0, 0, 400, 0, 0, 0, 0x80, 4, 0, 0, 0, "MS Gothic"};
    WNDCLASSA wc = {0};
    HANDLE font;
    HWND made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgspy: start\r\n");
    SetCursorPos(900, 700);
    wc.style = 3;
    wc.proc = proc;
    wc.window_extra = 30;
    wc.instance = module;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(5);
    wc.class_name = CLASS_NAME;
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    font = CreateFontIndirectA(&face);
    made = CreateWindowExA(8, CLASS_NAME, CLASS_NAME, 0x00400000u, 40, 40, 316, 189, NULL, NULL, module, NULL);
    text = CreateWindowExA(0, "STATIC", "Static text", 0x50000001u, 0, 10, 300, 20, made, NULL, module, NULL);
    check = CreateWindowExA(0, "BUTTON", "Check", 0x50030003u, 30, 40, 100, 20, made, (HMENU)ID_CHECK, module, NULL);
    ok = CreateWindowExA(0, "BUTTON", "OK", 0x50010000u, 20, 80, 60, 24, made, (HMENU)ID_OK, module, NULL);
    quit = CreateWindowExA(0, "BUTTON", "Quit", 0x50010000u, 101, 80, 61, 25, made, (HMENU)ID_QUIT, module, NULL);
    more = CreateWindowExA(0, "BUTTON", "More", 0x50010003u, 180, 40, 100, 20, made, (HMENU)ID_MORE, module, NULL);
    SendMessageA(text, 0x0030u, (WPARAM)font, 0);
    SendMessageA(check, 0x0030u, (WPARAM)font, 0);
    SendMessageA(ok, 0x0030u, (WPARAM)font, 0);
    SendMessageA(quit, 0x0030u, (WPARAM)font, 0);
    SendMessageA(more, 0x0030u, (WPARAM)font, 0);
    SetFocus(ok);
    ShowWindow(made, 5);
    UpdateWindow(made);
    old_button = (WNDPROC)SetWindowLongA(check, GWL_WNDPROC, (LONG)proc);
    SetWindowLongA(ok, GWL_WNDPROC, (LONG)proc);
    SetWindowLongA(quit, GWL_WNDPROC, (LONG)proc);
    SetWindowLongA(more, GWL_WNDPROC, (LONG)proc);
    window = made;
    pump("shown");
    at(100, 20);
    pump("over.text");
    at(35, 50);
    pump("over.check");
    mouse(MOUSEEVENTF_LEFTDOWN);
    pump("check.down");
    mouse(MOUSEEVENTF_LEFTUP);
    pump("check.up");
    Sleep(600);
    mouse(MOUSEEVENTF_LEFTDOWN);
    mouse(MOUSEEVENTF_LEFTUP);
    pump("check.first");
    mouse(MOUSEEVENTF_LEFTDOWN);
    mouse(MOUSEEVENTF_LEFTUP);
    pump("check.double");
    at(30, 90);
    pump("over.ok");
    mouse(MOUSEEVENTF_LEFTDOWN);
    pump("ok.down");
    at(5, 90);
    pump("ok.leave");
    at(30, 90);
    pump("ok.back");
    at(5, 90);
    mouse(MOUSEEVENTF_LEFTUP);
    pump("ok.outside");
    at(30, 90);
    Sleep(600);
    mouse(MOUSEEVENTF_LEFTDOWN);
    mouse(MOUSEEVENTF_LEFTUP);
    pump("ok.click");
    Sleep(600);
    mouse(MOUSEEVENTF_LEFTDOWN);
    mouse(MOUSEEVENTF_LEFTUP);
    pump("ok.first");
    mouse(MOUSEEVENTF_LEFTDOWN);
    mouse(MOUSEEVENTF_LEFTUP);
    pump("ok.double");
    at(110, 90);
    pump("over.quit");
    mouse(MOUSEEVENTF_LEFTDOWN);
    pump("quit.down");
    mouse(MOUSEEVENTF_LEFTUP);
    pump("quit.up");
    at(5, 120);
    mouse(MOUSEEVENTF_LEFTDOWN);
    pump("window.down");
    mouse(MOUSEEVENTF_LEFTUP);
    pump("window.up");
    at(5, 20);
    mouse(MOUSEEVENTF_LEFTDOWN);
    mouse(MOUSEEVENTF_LEFTUP);
    pump("text.click");
    key(0x0D, 0x1C);
    pump("return.quit");
    key(0x09, 0x0F);
    pump("tab.check");
    key(0x0D, 0x1C);
    pump("return.check");
    key(0x09, 0x0F);
    pump("tab.ok");
    key_down(0x20, 0x39);
    pump("space.down");
    key_up(0x20, 0x39);
    pump("space.up");
    key(0x09, 0x0F);
    pump("tab.quit");
    key_down(0x10, 0x2A);
    key(0x09, 0x0F);
    key_up(0x10, 0x2A);
    pump("shift.tab.ok");
    old_static = (WNDPROC)SetWindowLongA(text, GWL_WNDPROC, (LONG)proc);
    key(0x27, 0x4D);
    pump("right");
    key(0x28, 0x50);
    pump("down");
    key(0x28, 0x50);
    pump("down.last");
    key(0x28, 0x50);
    pump("down.wrap");
    SetLastError(MARK);
    SetFocus(more);
    pump("focus.more");
    key(0x25, 0x4B);
    pump("left.more");
    key(0x25, 0x4B);
    pump("left");
    key(0x26, 0x48);
    pump("up");
    key(0x26, 0x48);
    pump("up.wrap");
    SetLastError(MARK);
    SetFocus(check);
    pump("focus.check");
    key(0x1B, 0x01);
    pump("escape");
    at(185, 50);
    pump("over.more");
    mouse(MOUSEEVENTF_LEFTDOWN);
    mouse(MOUSEEVENTF_LEFTUP);
    pump("more.click");
    SetLastError(MARK);
    SetFocus(ok);
    pump("focus.ok");
    at(30, 90);
    pump("over.undefault");
    mouse(MOUSEEVENTF_LEFTDOWN);
    mouse(MOUSEEVENTF_LEFTUP);
    pump("undefault.click");
    SetLastError(MARK);
    SetFocus(check);
    SetLastError(MARK);
    SendMessageA(quit, 0x00F4u, 1, 1);
    pump("default.quit");
    at(110, 90);
    pump("over.default");
    mouse(MOUSEEVENTF_LEFTDOWN);
    mouse(MOUSEEVENTF_LEFTUP);
    pump("default.click");
    order();
    {
        BOOL destroyed = DestroyWindow(made);
        put_events();
        put_value("destroy", (DWORD)destroyed);
    }
    leave_keyboard_last();
    put("\r\ndlgspy: exit\r\n");
    put_held();
    ExitProcess(42);
}
