/*
 * 自分のクラスのダイアログの上のチェックボックスと押しボタンを、SendInput のマウスとキーで動かすシナリオ。
 * 起動のときの設定の窓 (guest/bootdlg.c、体験版 2037) を人が使うときに届くメッセージを、窓の手続きと、取り出した
 * メッセージと、IsDialogMessageA の答えで書く。
 *
 * 終わりに、体験版 2061 と同じく、押したボタンをその WM_COMMAND の中で止めて (EnableWindow)、止めたボタンの上のマウスの宛先を書く。
 *
 * - msg: 窓の手続きが受けたメッセージ (字下げは入れ子)。
 * - peek: 取り出したメッセージ (子へのものも)。続けて同じ WM_MOUSEMOVE は一度だけ書く。
 */
#include "out.h"
#include "input.h"

/* 列が空か確かめる間隔 (ミリ秒)。 */
#define QUIET 40u
#define QS_PAINT 0x0020u

IMPORT DWORD WINAPI GetQueueStatus(UINT flags);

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

IMPORT LRESULT WINAPI DefDlgProcA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI IsDialogMessageA(HWND hwnd, MSG *msg);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetCapture(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HANDLE WINAPI CreateFontIndirectA(const LOGFONTA *font);

#define MARK 1234u
#define CLASS_NAME "SakeCtlInput"
#define ID_CHECK 10000
#define ID_OK 10001

static HWND window;
static HWND text;
static HWND check;
static HWND ok;
static int depth;
/* WM_COMMAND の中でボタンを止めるか。 */
static int stops;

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

static void indent(void) {
    int i;
    for (i = 0; i < depth; i++) {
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
    case 0x0047u: { /* WM_WINDOWPOSCHANGED */
        const WINDOWPOS *pos = (const WINDOWPOS *)lparam;
        put_value(" flags", pos->flags);
        put_value(" after", pos->insert_after == NULL ? 0u : pos->insert_after == window ? 1u : 2u);
        break;
    }
    case 0x001Cu: /* WM_ACTIVATEAPP */
    case 0x0085u: /* WM_NCPAINT */
        put_value(" wparam_low", wparam <= 1 ? wparam : 2u);
        break;
    case 0x0014u: /* WM_ERASEBKGND */
        break;
    default:
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    }
}

/* 押したボタンを、フォーカスを他へ移してから止める。 */
static void stop(void) {
    BOOL before;
    SetFocus(check);
    SetLastError(MARK);
    before = EnableWindow(ok, FALSE);
    indent();
    put_value("stop", (DWORD)before);
    put_value(" error", GetLastError());
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD error = GetLastError();
    if (window == NULL || msg >= 0xC000u || (msg == 0x007Fu && lparam != 0) || msg == 0x003Du) {
        return DefDlgProcA(hwnd, msg, wparam, lparam);
    }
    indent();
    put_value("msg", msg);
    put_value(" error", error);
    put_args(msg, wparam, lparam);
    put("\r\n");
    SetLastError(error);
    depth++;
    if (msg == 0x0111u) {
        result = 0;
        if (stops) {
            stop();
        }
    } else {
        result = DefDlgProcA(hwnd, msg, wparam, lparam);
    }
    depth--;
    error = GetLastError();
    if (msg < 0x0132u || msg > 0x0138u) {
        indent();
        put_value("ret", msg);
        put_value(" result", (DWORD)result);
        put_value(" error", error);
        put("\r\n");
    }
    SetLastError(error);
    return result;
}

static void state(const char *name) {
    put(name);
    put_value(" check", (DWORD)SendMessageA(check, 0x00F0u, 0, 0));
    put_value(" check_state", (DWORD)SendMessageA(check, 0x00F2u, 0, 0));
    put_value(" ok_state", (DWORD)SendMessageA(ok, 0x00F2u, 0, 0));
    put_window(" focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put_window(" foreground", GetForegroundWindow());
    put_window(" capture", GetCapture());
    put("\r\n");
}

/*
 * WM_PAINT が待っていれば、続くマウスの動きが列に入るまで待つ。止めたコントロールの下のマウスの動きは、Windows が少し
 * 後から作って列に入れる。WM_PAINT は他のメッセージより後に取り出されるので、待てば順は動きの届く速さで変わらない。
 */
static void settle_before_paint(void) {
    if (GetQueueStatus(QS_PAINT) >> 16 != 0) {
        Sleep(3 * QUIET);
    }
}

/* 列が空になるまで、間を空けて三度確かめながら回す。 */
static void pump(const char *name) {
    static MSG last;
    MSG msg;
    int idle = 0;
    put(name);
    put(":\r\n");
    depth = 1;
    last.message = 0;
    while (idle < 3) {
        BOOL done;
        settle_before_paint();
        SetLastError(MARK);
        if (!PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            idle++;
            Sleep(QUIET);
            continue;
        }
        if (msg.message >= 0xC000u || (msg.hwnd != NULL && msg.hwnd != window && msg.hwnd != text && msg.hwnd != check && msg.hwnd != ok)) {
            DispatchMessageA(&msg);
            continue;
        }
        if (msg.message != 0x0200u || last.message != 0x0200u || last.hwnd != msg.hwnd || last.lparam != msg.lparam) {
            indent();
            put_value("peek", msg.message);
            put_window(" to", msg.hwnd);
            put_value(" wparam", msg.wparam);
            put_value(" lparam", (DWORD)msg.lparam);
            put("\r\n");
        }
        last = msg;
        SetLastError(MARK);
        depth++;
        done = IsDialogMessageA(window, &msg);
        depth--;
        if (msg.message != 0x0200u) {
            indent();
            put_value("isdialog", (DWORD)done);
            put_value(" error", GetLastError());
            put("\r\n");
        }
        if (!done) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
    }
    depth = 0;
    state("  now");
}

static void mouse(DWORD flags) {
    static INPUT input;
    input.type = INPUT_MOUSE;
    input.u.mi.flags = flags;
    SendInput(1, &input, sizeof(INPUT));
}

static void key(WORD vk, WORD scan) {
    static INPUT inputs[2];
    inputs[0].type = INPUT_KEYBOARD;
    inputs[0].u.ki.vk = vk;
    inputs[0].u.ki.scan = scan;
    inputs[0].u.ki.flags = 0;
    inputs[1] = inputs[0];
    inputs[1].u.ki.flags = KEYEVENTF_KEYUP;
    SendInput(2, inputs, sizeof(INPUT));
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    LOGFONTA face = {12, 0, 0, 0, 400, 0, 0, 0, 0x80, 4, 0, 0, 0, "MS Gothic"};
    WNDCLASSA wc = {0};
    HANDLE font;
    HWND made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ctlinput: start\r\n");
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
    made = CreateWindowExA(8, CLASS_NAME, CLASS_NAME, 0x00400000u, 40, 40, 300, 150, NULL, NULL, module, NULL);
    text = CreateWindowExA(0, "STATIC", "Static text", 0x50000001u, 0, 10, 300, 40, made, NULL, module, NULL);
    check = CreateWindowExA(0, "BUTTON", "Check", 0x50030003u, 30, 40, 200, 20, made, (HMENU)ID_CHECK, module, NULL);
    ok = CreateWindowExA(0, "BUTTON", "OK", 0x50010000u, 100, 80, 100, 30, made, (HMENU)ID_OK, module, NULL);
    SendMessageA(text, 0x0030u, (WPARAM)font, 0);
    SendMessageA(check, 0x0030u, (WPARAM)font, 0);
    SendMessageA(ok, 0x0030u, (WPARAM)font, 0);
    SetFocus(ok);
    ShowWindow(made, 5);
    UpdateWindow(made);
    window = made;
    pump("shown");
    SetCursorPos(40 + 8 + 100, 40 + 31 + 20);
    pump("over.text");
    SetCursorPos(40 + 8 + 35, 40 + 31 + 50);
    pump("over.check");
    mouse(MOUSEEVENTF_LEFTDOWN);
    pump("check.down");
    mouse(MOUSEEVENTF_LEFTUP);
    pump("check.up");
    SetCursorPos(40 + 8 + 5, 40 + 31 + 100);
    pump("over.window");
    SetCursorPos(40 + 8 + 110, 40 + 31 + 90);
    pump("over.ok");
    mouse(MOUSEEVENTF_LEFTDOWN);
    pump("ok.down");
    SetCursorPos(40 + 8 + 5, 40 + 31 + 90);
    pump("ok.leave");
    SetCursorPos(40 + 8 + 110, 40 + 31 + 90);
    pump("ok.back");
    mouse(MOUSEEVENTF_LEFTUP);
    pump("ok.up");
    key(0x09, 0x0F);
    pump("key.tab");
    key(0x20, 0x39);
    pump("key.space");
    key(0x09, 0x0F);
    pump("key.tab.again");
    key(0x20, 0x39);
    pump("key.space.ok");
    key(0x0D, 0x1C);
    pump("key.return");
    key(0x1B, 0x01);
    pump("key.escape");
    stops = 1;
    mouse(MOUSEEVENTF_LEFTDOWN);
    pump("stopping.down");
    mouse(MOUSEEVENTF_LEFTUP);
    pump("stopping.up");
    SetCursorPos(40 + 8 + 112, 40 + 31 + 92);
    pump("over.stopped");
    mouse(MOUSEEVENTF_LEFTDOWN);
    pump("stopped.down");
    mouse(MOUSEEVENTF_LEFTUP);
    pump("stopped.up");
    put_value("destroy", (DWORD)DestroyWindow(made));
    put("\r\nctlinput: exit\r\n");
    ExitProcess(42);
}
