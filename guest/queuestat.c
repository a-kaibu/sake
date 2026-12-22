/*
 * 列の状態の印 (user32 の GetQueueStatus・GetInputState) と、別のスレッドとのやり取り (ReplyMessage・PostThreadMessageA)。
 *
 * - bit: 印を一つずつ問う GetQueueStatus の答えと最後のエラー。
 * - part: 一つの種類だけを問うたとき、他の種類の新しい印が残るか。
 * - look: 選び方のある PeekMessageA・GetMessageA の後の印と、MsgWaitForMultipleObjects の答え。
 * - paint: 描き直しの要る見えるウィンドウ。
 * - quit: WM_QUIT を取り出した後の印がいつ降りるか。
 * - sent: 別のスレッドから送られたメッセージと、手続きの中の ReplyMessage。
 * - thread: 列の無いスレッドと在るスレッドへの PostThreadMessageA。
 * - input: SendInput のキー・マウスの動き・ボタンの印と GetInputState と GetMessageExtraInfo。
 */
#include "wintree.h"
#include "input.h"
#include "paint.h"

IMPORT DWORD WINAPI GetQueueStatus(UINT flags);
IMPORT BOOL WINAPI GetInputState(void);
IMPORT HANDLE WINAPI GetSysColorBrush(int index);
IMPORT LONG WINAPI GetMessageTime(void);
IMPORT LONG WINAPI GetMessageExtraInfo(void);
IMPORT LONG WINAPI SetMessageExtraInfo(LONG value);
IMPORT BOOL WINAPI ReplyMessage(LRESULT result);
IMPORT BOOL WINAPI InSendMessage(void);
IMPORT DWORD WINAPI InSendMessageEx(LPVOID reserved);
IMPORT BOOL WINAPI PostThreadMessageA(DWORD thread, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT DWORD WINAPI MsgWaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD millis, DWORD mask);
IMPORT BOOL WINAPI ValidateRect(HWND hwnd, const RECT *rect);
IMPORT void WINAPI Sleep(DWORD ms);

#define ALL 0x05FFu

static HWND win;
static HANDLE ready;
static HANDLE go;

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
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&m);
    }
    GetQueueStatus(ALL);
    SetLastError(MARK);
}

static void state(const char *name) {
    put(name);
    put("\r\n");
    SetLastError(MARK);
    answer("  wait", MsgWaitForMultipleObjects(0, NULL, FALSE, 0, 0x4FF));
    answer("  status", GetQueueStatus(ALL));
    answer("  again", GetQueueStatus(ALL));
    answer("  wait", MsgWaitForMultipleObjects(0, NULL, FALSE, 0, 0x4FF));
    answer("  input", (DWORD)GetInputState());
}

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x500) {
        SetLastError(MARK);
        answer("  in", (DWORD)InSendMessage());
        answer("  ex", InSendMessageEx(NULL));
        answer("  status", GetQueueStatus(ALL));
        answer("  reply", (DWORD)ReplyMessage(7));
        answer("  in", (DWORD)InSendMessage());
        answer("  ex", InSendMessageEx(NULL));
        answer("  reply", (DWORD)ReplyMessage(8));
        return 9;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static DWORD WINAPI sender(LPVOID parameter) {
    SetEvent(ready);
    return (DWORD)SendMessageA(win, 0x500, (WPARAM)parameter, 0);
}

static DWORD WINAPI listener(LPVOID parameter) {
    MSG m;
    (void)parameter;
    SetEvent(ready);
    WaitForSingleObject(go, 0xFFFFFFFFu);
    PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE);
    SetEvent(ready);
    WaitForSingleObject(go, 0xFFFFFFFFu);
    if (!PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        return 0;
    }
    return m.message;
}

static void look(const char *name, HWND hwnd, UINT first, UINT last, int how) {
    MSG m;
    drain();
    PostMessageA(tree[LONE], 0x401, 1, 0);
    PostMessageA(tree[LONE], 0x402, 2, 0);
    m.message = 0;
    SetLastError(MARK);
    put("look.");
    put(name);
    if (how == 2) {
        answer(" get", (DWORD)GetMessageA(&m, hwnd, first, last));
    } else {
        answer(" peek", (DWORD)PeekMessageA(&m, hwnd, first, last, how));
    }
    state(name);
}

static void send(DWORD type, DWORD a, DWORD flags, DWORD extra) {
    INPUT input;
    if (GetForegroundWindow() != win) {
        put("guard: not foreground, nothing sent\r\n");
        ExitProcess(3);
    }
    input.type = type;
    if (type == 0) {
        input.u.mi.dx = (LONG)a;
        input.u.mi.dy = (LONG)a;
        input.u.mi.mouse_data = 0;
        input.u.mi.flags = flags;
        input.u.mi.time = 0;
        input.u.mi.extra = extra;
    } else {
        input.u.ki.vk = (unsigned short)a;
        input.u.ki.scan = 0;
        input.u.ki.flags = flags;
        input.u.ki.time = 0;
        input.u.ki.extra = extra;
    }
    answer("send", SendInput(1, &input, sizeof input));
    Sleep(100);
}

static void taken(const char *name, UINT first, UINT last) {
    MSG m;
    m.message = 0;
    SetLastError(MARK);
    put(name);
    answer(" got", (DWORD)PeekMessageA(&m, NULL, first, last, PM_REMOVE));
    put("  message=");
    put_hex(m.message);
    put("\r\n");
    answer("  extra", (DWORD)GetMessageExtraInfo());
}

void entry(void) {
    HANDLE thread;
    DWORD id;
    DWORD code;
    DWORD first;
    MSG m;
    int i;
    plant();
    put("queuestat: start\r\n");
    SetWindowLongA(tree[LONE], -4, (LONG)proc);
    win = tree[LONE];
    drain();
    for (i = 0; i < 32; i++) {
        put("bit ");
        put_hex(1u << i);
        answer(" status", GetQueueStatus(1u << i));
    }
    put("brushes");
    for (i = 0; i < 40; i++) {
        put(GetSysColorBrush(i) != NULL ? " 1" : " 0");
    }
    put("\r\n");
    PostMessageA(win, 0x401, 0, 0);
    PostMessageA(win, 0x402, 0, 0);
    answer("part.key", GetQueueStatus(1));
    answer("part.wait", MsgWaitForMultipleObjects(0, NULL, FALSE, 0, 0x4FF));
    answer("part.all", GetQueueStatus(0x100));
    answer("part.posted", GetQueueStatus(8));
    answer("part.both", GetQueueStatus(0x108));

    look("window", win, 0, 0, 0);
    look("other", tree[TOP], 0, 0, 0);
    look("thread", (HWND)-1, 0, 0, 0);
    look("range", NULL, 0x402, 0x402, 0);
    look("miss", NULL, 0x600, 0x601, 0);
    look("window.take", win, 0, 0, 1);
    look("range.take", NULL, 0x402, 0x402, 1);
    look("any.get", NULL, 0, 0, 2);
    look("window.get", win, 0, 0, 2);
    look("range.get", NULL, 0x402, 0x402, 2);

    drain();
    PostMessageA(win, 0x401, 0, 0);
    PeekMessageA(&m, NULL, 0, 0, PM_REMOVE);
    first = (DWORD)m.time;
    Sleep(60);
    PostMessageA(win, 0x402, 0, 0);
    SetMessageExtraInfo(0x55);
    SetLastError(MARK);
    answer("kept.peek", (DWORD)PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE));
    answer("kept.is_first", (DWORD)((DWORD)GetMessageTime() == first));
    answer("kept.is_second", (DWORD)((DWORD)GetMessageTime() == m.time));
    answer("kept.extra", (DWORD)GetMessageExtraInfo());
    answer("kept.miss", (DWORD)PeekMessageA(&m, NULL, 0x600, 0x601, PM_REMOVE));
    answer("kept.extra", (DWORD)GetMessageExtraInfo());
    drain();
    SetTimer(win, 5, 10, NULL);
    Sleep(60);
    PeekMessageA(&m, NULL, 0x600, 0x601, 0);
    state("timer.miss");
    KillTimer(win, 5);
    state("timer.killed");

    drain();
    PostQuitMessage(6);
    taken("quit.take", 0, 0);
    state("quit.taken");
    taken("quit.miss", 0x600, 0x601);
    state("quit.missed");
    taken("quit.empty", 0, 0);
    state("quit.emptied");
    PostMessageA(win, 0x401, 0, 0);
    taken("last.take", 0, 0);
    state("last.taken");
    PostMessageA(win, 0x401, 0, 0);
    PostMessageA(win, 0x402, 0, 0);
    PostQuitMessage(6);
    taken("mixed.first", 0, 0);
    taken("mixed.second", 0, 0);
    state("mixed.quit");
    drain();

    ready = CreateEventA(NULL, FALSE, FALSE, NULL);
    go = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, sender, NULL, 0, &id);
    WaitForSingleObject(ready, 0xFFFFFFFFu);
    Sleep(100);
    state("sent.waiting");
    put("sent.handled\r\n");
    PeekMessageA(&m, NULL, 0, 0, PM_REMOVE);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    GetExitCodeThread(thread, &code);
    SetLastError(MARK);
    answer("sent.result", code);
    state("sent.after");

    thread = CreateThread(NULL, 0, listener, NULL, 0, &id);
    WaitForSingleObject(ready, 0xFFFFFFFFu);
    SetLastError(MARK);
    answer("thread.without", (DWORD)PostThreadMessageA(id, 0x405, 7, 8));
    SetEvent(go);
    WaitForSingleObject(ready, 0xFFFFFFFFu);
    SetLastError(MARK);
    answer("thread.with", (DWORD)PostThreadMessageA(id, 0x405, 7, 8));
    SetEvent(go);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    GetExitCodeThread(thread, &code);
    SetLastError(MARK);
    answer("thread.got", code);
    answer("thread.ended", (DWORD)PostThreadMessageA(id, 0x405, 7, 8));
    answer("thread.none_high", (DWORD)PostThreadMessageA(3, 0x20405, 7, 8));
    answer("thread.pointer", (DWORD)PostThreadMessageA(GetCurrentThreadId(), 0x0C, 0, 0));
    answer("thread.listbox", (DWORD)PostThreadMessageA(GetCurrentThreadId(), 0x189, 0, 0));
    answer("thread.char", (DWORD)PostThreadMessageA(GetCurrentThreadId(), 0x102, 0x12345678, 0));
    PeekMessageA(&m, NULL, 0, 0, PM_REMOVE);
    put("thread.char ");
    put_hex(m.message);
    put(" ");
    put_hex(m.wparam);
    put("\r\n");

    win = CreateWindowExA(0, "SakeTreeClass", "", WS_POPUP | WS_VISIBLE, 0, 0, 200, 200, NULL, NULL, GetModuleHandleA(NULL), NULL);
    SetForegroundWindow(win);
    Sleep(200);
    drain();
    ValidateRect(win, NULL);
    drain();
    InvalidateRect(win, NULL, FALSE);
    state("paint.new");
    PeekMessageA(&m, NULL, 0, 0, 0);
    state("paint.peeked");
    ValidateRect(win, NULL);
    state("paint.valid");
    drain();

    send(1, 0x7C, 0, 0x77);
    state("key.down");
    taken("key.take", 0, 0);
    state("key.taken");
    send(1, 0x7C, 2, 0x78);
    state("key.up");
    drain();
    send(0, 50, 0x8001, 0x79);
    drain();
    send(0, 500, 0x8001, 0x7A);
    state("mouse.move");
    taken("mouse.take", 0, 0);
    send(0, 0, 2, 0x7B);
    state("mouse.down");
    drain();
    send(0, 0, 4, 0x7C);
    state("mouse.up");
    drain();
    put("queuestat: end\r\n");
    ExitProcess(42);
}
