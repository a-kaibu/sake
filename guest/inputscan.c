/*
 * 番号の範囲のある PeekMessageA が、入力の種類ごとの新しい印を降ろすか (user32)。
 *
 * - scan: 一つの番号だけの範囲を 0 から 0x3FF まで順に試し、印を降ろした番号の区間を書く。
 * - turned: 下限が上限より大きい範囲。
 * - posted: 投函の印と範囲。
 * - raw: 動きの後に、動きを含まない範囲で見てから、範囲の無い取り出しを続けたときの印。
 * - edge: 逆順の範囲の端と、上限が 0 の範囲。
 * - asked: 動きの印を GetQueueStatus で降ろした後の取り出しの印。
 * - unread: 取り出さないタイマーの次の期限が来たときの印。
 * - mask: MsgWaitForMultipleObjects の待つ種類の一つずつの印の答えと最後のエラー。
 * 印は MsgWaitForMultipleObjects (印を変えない) で見る。
 */
#include "wintree.h"
#include "input.h"
#include "paint.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT DWORD WINAPI GetQueueStatus(UINT flags);
IMPORT BOOL WINAPI ValidateRect(HWND hwnd, const RECT *rect);
IMPORT DWORD WINAPI MsgWaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD millis, DWORD mask);
IMPORT void WINAPI Sleep(DWORD ms);

static HWND win;

static void drain(void) {
    MSG m;
    int i;
    for (i = 0; i < 2; i++) {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&m);
        }
        Sleep(5);
    }
    ValidateRect(win, NULL);
    GetQueueStatus(0x5FF);
    SetLastError(MARK);
}

static void send(DWORD type, DWORD a, DWORD flags) {
    INPUT input;
    if (GetForegroundWindow() != win) {
        put("guard: not foreground, nothing sent\r\n");
        ExitProcess(3);
    }
    input.type = type;
    if (type == INPUT_MOUSE) {
        input.u.mi.dx = (LONG)a;
        input.u.mi.dy = (LONG)a;
        input.u.mi.mouse_data = 0;
        input.u.mi.flags = flags;
        input.u.mi.time = 0;
        input.u.mi.extra = 0;
    } else {
        input.u.ki.vk = (WORD)a;
        input.u.ki.scan = 0;
        input.u.ki.flags = flags;
        input.u.ki.time = 0;
        input.u.ki.extra = 0;
    }
    SendInput(1, &input, sizeof input);
    Sleep(30);
}

enum { KEY, MOVE, BUTTON, TIMER, PAINT, KINDS };

static const char *const kinds[KINDS] = {"key", "move", "button", "timer", "paint"};
static const DWORD masks[KINDS] = {1, 2, 4, 0x10, 0x20};
static int moves;

static void make(int kind) {
    switch (kind) {
        case KEY:
            send(INPUT_KEYBOARD, 0x7C, 0);
            break;
        case MOVE:
            send(INPUT_MOUSE, moves++ % 2 ? 100 : 160, 0x8001);
            break;
        case BUTTON:
            send(INPUT_MOUSE, 0, MOUSEEVENTF_LEFTDOWN);
            break;
        case TIMER:
            SetTimer(win, 5, 100, NULL);
            Sleep(130);
            break;
        default:
            InvalidateRect(win, NULL, 0);
            break;
    }
}

static void unmake(int kind) {
    if (kind == KEY) {
        send(INPUT_KEYBOARD, 0x7C, KEYEVENTF_KEYUP);
    } else if (kind == BUTTON) {
        send(INPUT_MOUSE, 0, MOUSEEVENTF_LEFTUP);
    } else if (kind == TIMER) {
        KillTimer(win, 5);
    }
}


static BOOL marked(DWORD mask) {
    return MsgWaitForMultipleObjects(0, NULL, FALSE, 0, mask) == 0;
}

static void peek(UINT first, UINT last) {
    MSG m;
    PeekMessageA(&m, NULL, first, last, PM_NOREMOVE);
}

/* kind の印を立てた列を作る。動きは一度見て、装置からの知らせを列へ移しておく。 */
static void fresh(int kind) {
    drain();
    unmake(kind);
    drain();
    make(kind);
    if (kind == MOVE) {
        peek(0, 0);
    }
}

static void scan(int kind) {
    UINT number;
    UINT start = 0;
    BOOL inside = 0;
    put("scan ");
    put(kinds[kind]);
    fresh(kind);
    put(marked(masks[kind]) ? " ready" : " unready");
    for (number = 1; number < 0x400; number++) {
        BOOL cleared;
        peek(number, number);
        cleared = !marked(masks[kind]);
        if (cleared) {
            fresh(kind);
        }
        if (cleared && !inside) {
            start = number;
        }
        if (!cleared && inside) {
            put(" ");
            put_hex(start);
            put("-");
            put_hex(number - 1);
        }
        inside = cleared;
    }
    put("\r\n");
}

static const UINT turned[][2] = {{0x10F, 0x100}, {0x110, 0xFF}, {0x111, 0xFE}, {0x300, 0x10}, {0x300, 0x101}, {0x300, 0x201}, {0x20F, 0x200}, {0x300, 0x90}, {0x120, 0x110}, {0x800, 0x700}, {0xFFFFFFFF, 1}, {1, 0}, {0, 0xFFFFFFFF}, {0x101, 0x200}, {0, 0x50}, {0x90, 0x120}};

static void turns(int kind) {
    int i;
    put("turned ");
    put(kinds[kind]);
    for (i = 0; i < (int)(sizeof turned / sizeof turned[0]); i++) {
        fresh(kind);
        put(marked(masks[kind]) ? " " : " unready");
        peek(turned[i][0], turned[i][1]);
        put(marked(masks[kind]) ? "1" : "0");
    }
    put("\r\n");
}

static void posts(void) {
    int i;
    put("posted");
    for (i = 0; i < (int)(sizeof turned / sizeof turned[0]); i++) {
        drain();
        PostMessageA(win, 0x401, 0, 0);
        PostMessageA(win, 0x402, 0, 0);
        peek(turned[i][0], turned[i][1]);
        put(" ");
        put_hex(GetQueueStatus(0x108));
    }
    put("\r\n");
}

static const UINT edge[][2] = {{0x101, 0x100}, {0x100, 0xFF}, {0x10A, 0x109}, {0x109, 0x108}, {0x10B, 0x10A}, {0x109, 0}, {0x10A, 0}, {0x200, 0}, {0x300, 0}, {0x20, 0}, {0xA1, 0xA0}, {0xA2, 0xA1}, {0xAA, 0xA9}, {0xAB, 0xAA}, {0xA9, 0}, {0xAA, 0}, {0x201, 0x200}, {0x202, 0x201}, {0x20F, 0x20E}, {0x210, 0x20F}, {0x20E, 0}, {0x20F, 0}};

static void edges(int kind) {
    int i;
    put("edge ");
    put(kinds[kind]);
    for (i = 0; i < (int)(sizeof edge / sizeof edge[0]); i++) {
        fresh(kind);
        put(marked(masks[kind]) ? " " : " unready");
        peek(edge[i][0], edge[i][1]);
        put(marked(masks[kind]) ? "1" : "0");
    }
    put("\r\n");
}

static void askeds(void) {
    int i;
    put("asked");
    drain();
    make(MOVE);
    put(" ");
    put_hex(GetQueueStatus(2));
    for (i = 0; i < 3; i++) {
        peek(0, 0);
        put(" ");
        put_hex(GetQueueStatus(2));
    }
    drain();
    make(MOVE);
    peek(0x600, 0x601);
    put(" ");
    put_hex(GetQueueStatus(2));
    peek(0x600, 0x601);
    put(" ");
    put_hex(GetQueueStatus(2));
    peek(0, 0);
    put(" ");
    put_hex(GetQueueStatus(2));
    put("\r\n");
}

static void unread(void) {
    int i;
    drain();
    put("unread");
    SetTimer(win, 5, 300, NULL);
    Sleep(400);
    for (i = 0; i < 3; i++) {
        put(" ");
        put_hex(GetQueueStatus(0x10));
        Sleep(400);
    }
    peek(0, 0);
    put(" peek");
    for (i = 0; i < 3; i++) {
        put(" ");
        put_hex(GetQueueStatus(0x10));
        Sleep(400);
    }
    KillTimer(win, 5);
    put(" ");
    put_hex(GetQueueStatus(0x10));
    put("\r\n");
}

static void wait_masks(void) {
    int i;
    drain();
    for (i = -1; i < 32; i++) {
        DWORD mask = i < 0 ? 0 : 1u << i;
        DWORD got;
        SetLastError(MARK);
        got = MsgWaitForMultipleObjects(0, NULL, FALSE, 0, mask);
        put("mask ");
        put_hex(mask);
        put(" ");
        put_hex(got);
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
    }
}

static void raws(void) {
    static const UINT before[][2] = {{0x600, 0x601}, {0x100, 0x100}, {0x201, 0x201}, {0x200, 0x200}, {0xA0, 0xA0}, {0x113, 0x113}, {0x401, 0x401}};
    int i;
    put("raw");
    for (i = 0; i < (int)(sizeof before / sizeof before[0]); i++) {
        drain();
        make(MOVE);
        peek(before[i][0], before[i][1]);
        put(marked(2) ? " 1" : " 0");
        peek(0, 0);
        put(marked(2) ? "1" : "0");
        peek(0, 0);
        put(marked(2) ? "1" : "0");
    }
    put("\r\n");
}

void entry(void) {
    int kind;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    put("inputscan: start\r\n");
    take_last_input();
    win = CreateWindowExA(0, "SakeTreeClass", "", WS_POPUP, 0, 0, 300, 300, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(win, 5);
    SetForegroundWindow(win);
    Sleep(300);
    drain();
    send(INPUT_KEYBOARD, 0x7C, 0);
    send(INPUT_KEYBOARD, 0x7C, KEYEVENTF_KEYUP);
    send(INPUT_MOUSE, 50, 0x8001);
    Sleep(200);
    drain();
    for (kind = 0; kind < KINDS; kind++) {
        scan(kind);
        turns(kind);
    }
    unmake(TIMER);
    posts();
    raws();
    edges(KEY);
    unmake(KEY);
    edges(BUTTON);
    unmake(BUTTON);
    askeds();
    unread();
    wait_masks();
    put("inputscan: end\r\n");
    ExitProcess(42);
}
