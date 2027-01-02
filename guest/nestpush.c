/*
 * 子の子の押しボタンを SendInput のマウスで押すゲスト (user32)。Win16 の Castle of the Winds は、上の道具の並び (一番上の窓の子) の上に
 * 押しボタンを並べる。
 *
 * 一番上の窓と、その子のパネルと、パネルの子の押しボタンを作り、ボタンを左で押して離す。届くメッセージ (guest/winlog.h。
 * WM_MOUSEACTIVATE と WM_PARENTNOTIFY の親への順、WM_COMMAND の宛先) と、押した後のフォーカスと活性を書く。同じ実行ファイルを Windows
 * 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "winlog.h"

typedef struct {
    DWORD type;
    LONG dx;
    LONG dy;
    DWORD data;
    DWORD flags;
    DWORD time;
    DWORD extra;
} MOUSE_INPUT;

IMPORT UINT WINAPI SendInput(UINT count, const void *inputs, int size);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetCapture(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

/* このプロセスが最後の入力を受けたことにする (Shift の押しと離し)。 */
static void take_last_input(void) {
    static struct {
        DWORD type;
        unsigned short vk;
        unsigned short scan;
        DWORD flags;
        DWORD time;
        DWORD extra;
        DWORD union_rest[2];
    } keys[2];
    keys[0].type = 1;
    keys[0].vk = 0x10;
    keys[1].type = 1;
    keys[1].vk = 0x10;
    keys[1].flags = 2;
    SendInput(2, keys, sizeof keys[0]);
}

/* WM_MOUSEACTIVATE の wparam (一番上の窓) は名前で書き、WM_CTLCOLORBTN の DC とハンドル (実行のたびに変わる) は書かない。 */
static LRESULT CALLBACK push_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    name_first(hwnd);
    if (msg == 0x0135u) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    if (msg == 0x0210u && logging) {
        /* マウスの WM_PARENTNOTIFY の lParam は点 (知らせを受ける窓のクライアントの座標) なので値を書く。 */
        indent();
        put_window("proc", hwnd);
        put_value(" msg", msg);
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        put("\r\n");
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    if (msg == 0x0111u && logging) {
        /* WM_COMMAND の lParam はボタンのハンドルなので名前で書く。 */
        indent();
        put_window("proc", hwnd);
        put_value(" msg", msg);
        put_value(" wparam", wparam);
        put_window(" window", (HWND)lparam);
        put("\r\n");
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    if (msg != 0x0021u || !logging) {
        return log_proc(hwnd, msg, wparam, lparam);
    }
    indent();
    put_window("proc", hwnd);
    put_value(" msg", msg);
    put_window(" window", (HWND)wparam);
    put_value(" lparam", (DWORD)lparam);
    put("\r\n");
    depth++;
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    leave(hwnd, msg, lparam, result);
    return result;
}

/* 列が空になるまで配る (離した後の WM_MOUSEMOVE が来る回は実行ごとに違うので、区切りは書かない)。 */
static void pump(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (is_watched(msg.hwnd) && logging) {
            put_window("peek", msg.hwnd);
            put_value(" msg", msg.message);
            put_value(" wparam", msg.wparam);
            put_value(" lparam", (DWORD)msg.lparam);
            put("\r\n");
        }
        DispatchMessageA(&msg);
    }
}

static void button(DWORD flags) {
    static MOUSE_INPUT input;
    input.flags = flags;
    SendInput(1, &input, sizeof input);
    Sleep(50);
    pump();
    Sleep(50);
    pump();
}

static void state(const char *label, HWND target) {
    put(label);
    put_window(" focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put_window(" capture", GetCapture());
    put_value(" pushed", (DWORD)SendMessageA(target, 0x00f2u, 0, 0) & 4u);
    put("\r\n");
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND top, panel, push;
    RECT rect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    on_screen = 1;
    put("nestpush: start\r\n");
    wc.proc = push_proc;
    wc.instance = module;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeNestPush";
    RegisterClassA(&wc);
    take_last_input();
    name_next(0, "top");
    top = CreateWindowExA(0, "SakeNestPush", "top", 0x00CF0000u, 40, 40, 320, 240, NULL, NULL, module, NULL);
    ShowWindow(top, 5);
    SetForegroundWindow(top);
    name_next(1, "panel");
    panel = CreateWindowExA(0, "SakeNestPush", "panel", 0x46000000u, 10, 10, 250, 100, top, (HMENU)4, module, NULL);
    push = CreateWindowExA(0, "BUTTON", "Search", 0x50000000u, 20, 20, 80, 30, panel, (HMENU)2, module, NULL);
    watch(2, push, "push");
    ShowWindow(panel, 5);
    drain();
    GetWindowRect(push, &rect);
    SetCursorPos(rect.left + 20, rect.top + 10);
    Sleep(200);
    drain();
    state("before", push);
    /* 押しの間の WM_SETCURSOR も親へ尋ねる順を見るために書く。 */
    on_screen = 0;
    watched_by_others = 1;
    logging = 1;
    put("down\r\n");
    button(2);
    state("held", push);
    put("up\r\n");
    button(4);
    state("released", push);
    logging = 0;
    /* 間の窓が WS_EX_NOPARENTNOTIFY のとき。 */
    name_next(3, "quiet");
    panel = CreateWindowExA(4, "SakeNestPush", "quiet", 0x46000000u, 10, 120, 250, 80, top, (HMENU)5, module, NULL);
    push = CreateWindowExA(0, "BUTTON", "Rest", 0x50000000u, 20, 20, 80, 30, panel, (HMENU)6, module, NULL);
    watch(4, push, "rest");
    ShowWindow(panel, 5);
    drain();
    GetWindowRect(push, &rect);
    SetCursorPos(rect.left + 20, rect.top + 10);
    Sleep(200);
    drain();
    logging = 1;
    put("quiet.down\r\n");
    button(2);
    put("quiet.up\r\n");
    button(4);
    state("quiet", push);
    logging = 0;
    put("nestpush: end\r\n");
    ExitProcess(42);
}
