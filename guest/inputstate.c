/*
 * 列に入った入力の印 (user32 の GetInputState・GetQueueStatus)。
 *
 * - キー・マウスの動き・ボタン・タイマー・描き直しのそれぞれについて、番号の範囲のある PeekMessageA (その種類を含む範囲と含まない範囲) の
 *   後に残る印。
 * - GetInputState が見る印と、GetQueueStatus で確かめた後の答え。
 * - look: 同じ取り出しを続けたときの印 (最後のエラーは、ボタンの取り出しの間に他の口が書くので見ない)。
 * 前面のウィンドウを自分のものにしてから SendInput で入れる。印は問う種類だけを問う (他のプロセスの知らせの印は書かない)。
 */
#include "wintree.h"
#include "input.h"
#include "paint.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT DWORD WINAPI GetQueueStatus(UINT flags);
IMPORT BOOL WINAPI GetInputState(void);
IMPORT BOOL WINAPI ValidateRect(HWND hwnd, const RECT *rect);
IMPORT BOOL WINAPI PostThreadMessageA(DWORD thread, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT DWORD WINAPI MsgWaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD millis, DWORD mask);
IMPORT void WINAPI Sleep(DWORD ms);

static HWND win;

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void drain(void) {
    MSG m;
    int i;
    for (i = 0; i < 3; i++) {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&m);
        }
        Sleep(15);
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
    Sleep(60);
}

static void state(DWORD mask) {
    SetLastError(MARK);
    answer("  input", (DWORD)GetInputState());
    answer("  input", (DWORD)GetInputState());
    answer("  wait", MsgWaitForMultipleObjects(0, NULL, FALSE, 0, mask));
    answer("  status", GetQueueStatus(mask));
    answer("  input", (DWORD)GetInputState());
    answer("  again", GetQueueStatus(mask));
}

enum { KEY, MOVE, BUTTON, TIMER, PAINT, KINDS };

static const char *const kinds[KINDS] = {"key", "move", "button", "timer", "paint"};
static const DWORD masks[KINDS] = {1, 2, 4, 0x10, 0x20};
static const UINT ranges[][2] = {{0, 0}, {0x600, 0x601}, {0x100, 0x100}, {0x101, 0x101}, {0x109, 0x10F}, {0x200, 0x200}, {0x201, 0x201}, {0x202, 0x20A}, {0x113, 0x113}, {0x0F, 0x0F}, {0xFF, 0x300}, {0x100, 0}, {0x300, 0x10}};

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
            /* 一度だけ鳴った後で問う (短い間隔だと、取り出してから印を問うまでに次が鳴ることがある)。 */
            SetTimer(win, 5, 200, NULL);
            Sleep(260);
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

/* 同じ取り出しを続けたときの、番号と、その後の一つの種類の印。 */
static void look(const char *name, UINT how, DWORD mask) {
    MSG m;
    m.message = 0;
    SetLastError(MARK);
    put(name);
    put(" peek=");
    put_hex((DWORD)PeekMessageA(&m, NULL, 0, 0, how));
    SetLastError(MARK);
    put("  message=");
    put_hex(m.message);
    answer(" status", GetQueueStatus(mask));
}

static void repeats(void) {
    make(MOVE);
    look("move.first", PM_NOREMOVE, 2);
    look("move.second", PM_NOREMOVE, 2);
    look("move.take", PM_REMOVE, 2);
    look("move.none", PM_NOREMOVE, 2);
    drain();
    make(MOVE);
    look("move.straight", PM_REMOVE, 2);
    drain();
    make(BUTTON);
    look("button.first", PM_NOREMOVE, 4);
    look("button.take", PM_REMOVE, 6);
    look("button.none", PM_NOREMOVE, 6);
    unmake(BUTTON);
    drain();
    SetTimer(win, 5, 1000, NULL);
    Sleep(1100);
    look("timer.first", PM_NOREMOVE, 0x10);
    look("timer.second", PM_NOREMOVE, 0x10);
    look("timer.take", PM_REMOVE, 0x10);
    look("timer.none", PM_NOREMOVE, 0x10);
    Sleep(1000);
    answer("timer.again", GetQueueStatus(0x10));
    look("timer.again", PM_REMOVE, 0x10);
    KillTimer(win, 5);
    drain();
    InvalidateRect(win, NULL, 0);
    answer("paint.first", GetQueueStatus(0x20));
    InvalidateRect(win, NULL, 0);
    answer("paint.second", GetQueueStatus(0x20));
    look("paint.peek", PM_REMOVE, 0x20);
    InvalidateRect(win, NULL, 0);
    look("paint.peek", PM_REMOVE, 0x20);
    ValidateRect(win, NULL);
    InvalidateRect(win, NULL, 0);
    answer("paint.third", GetQueueStatus(0x20));
    drain();
}

void entry(void) {
    MSG m;
    int kind;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    put("inputstate: start\r\n");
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
        make(kind);
        put(kinds[kind]);
        put("\r\n");
        state(masks[kind]);
        drain();
        unmake(kind);
        drain();
        for (i = 0; i < (int)(sizeof ranges / sizeof ranges[0]); i++) {
            make(kind);
            put(kinds[kind]);
            put(" ");
            put_hex(ranges[i][0]);
            put(" ");
            put_hex(ranges[i][1]);
            m.message = 0;
            PeekMessageA(&m, NULL, ranges[i][0], ranges[i][1], PM_NOREMOVE);
            put(" message=");
            put_hex(m.message);
            SetLastError(MARK);
            answer(" status", GetQueueStatus(masks[kind]));
            drain();
            unmake(kind);
            drain();
        }
    }
    SetLastError(MARK);
    repeats();
    answer("none.pointer", (DWORD)PostThreadMessageA(3, 0x0C, 0, 0));
    answer("none.listbox", (DWORD)PostThreadMessageA(3, 0x189, 0, 0));
    put("inputstate: end\r\n");
    ExitProcess(42);
}
