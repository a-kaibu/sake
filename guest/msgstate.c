/*
 * 列と最後に取り出したメッセージの状態 (user32 の GetQueueStatus・GetInputState・GetMessageTime・GetMessagePos・GetMessageExtraInfo・
 * SetMessageExtraInfo・GetDoubleClickTime・GetShellWindow・ReplyMessage・PostThreadMessageA・GetSysColorBrush)。
 *
 * - queue: 投函・タイマー・PostQuitMessage・送ったメッセージの後の GetQueueStatus の二つの語 (続けて二度読む) と GetInputState。
 * - message: PeekMessageA の後の時刻と位置が MSG の欄と等しいか、送られた手続きの中でも変わらないか。
 * - thread: PostThreadMessageA の自分・無いスレッド、hwnd が NULL の MSG。
 */
#include "wintree.h"

IMPORT DWORD WINAPI GetQueueStatus(UINT flags);
IMPORT BOOL WINAPI GetInputState(void);
IMPORT LONG WINAPI GetMessageTime(void);
IMPORT DWORD WINAPI GetMessagePos(void);
IMPORT LONG WINAPI GetMessageExtraInfo(void);
IMPORT LONG WINAPI SetMessageExtraInfo(LONG value);
IMPORT UINT WINAPI GetDoubleClickTime(void);
IMPORT UINT WINAPI GetCaretBlinkTime(void);
IMPORT BOOL WINAPI ReplyMessage(LRESULT result);
IMPORT BOOL WINAPI PostThreadMessageA(DWORD thread, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HANDLE WINAPI GetSysColorBrush(int index);
IMPORT DWORD WINAPI GetObjectA(HANDLE object, int size, void *out);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT void WINAPI Sleep(DWORD milliseconds);

static LONG last_time;
static DWORD last_pos;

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

static void queue(const char *name, UINT flags) {
    put(name);
    put(" ");
    put_hex(flags);
    put("\r\n");
    SetLastError(MARK);
    answer("  first", GetQueueStatus(flags));
    answer("  second", GetQueueStatus(flags));
    answer("  input", (DWORD)GetInputState());
}

static LRESULT WINAPI heard(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x400) {
        SetLastError(MARK);
        answer("  inside.same_time", (DWORD)(GetMessageTime() == last_time));
        answer("  inside.same_pos", (DWORD)(GetMessagePos() == last_pos));
        answer("  inside.extra", (DWORD)GetMessageExtraInfo());
        answer("  inside.reply", (DWORD)ReplyMessage(7));
        return 9;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void take(const char *name) {
    MSG msg;
    DWORD got;
    put(name);
    put("\r\n");
    SetLastError(MARK);
    got = (DWORD)PeekMessageA(&msg, NULL, 0, 0, 1);
    answer("  got", got);
    if (got) {
        put("  to=");
        put(named(msg.hwnd));
        put(" message=");
        put_hex(msg.message);
        put(" wparam=");
        put_hex(msg.wparam);
        put(" lparam=");
        put_hex((DWORD)msg.lparam);
        put("\r\n");
        last_time = GetMessageTime();
        last_pos = GetMessagePos();
        answer("  same_time", (DWORD)(last_time == (LONG)msg.time));
        answer("  same_pos", (DWORD)(last_pos == (((DWORD)msg.pt.y << 16) | ((DWORD)msg.pt.x & 0xFFFFu))));
        answer("  extra", (DWORD)GetMessageExtraInfo());
    }
}

void entry(void) {
    static const int brushes[] = {-1, 0, 5, 15, 30, 31, 100};
    MSG msg;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    put("msgstate: start\r\n");
    SetLastError(MARK);
    answer("early.time", (DWORD)GetMessageTime());
    answer("early.pos", GetMessagePos());
    answer("early.extra", (DWORD)GetMessageExtraInfo());
    queue("early", 0x4FF);
    SetWindowLongA(tree[LONE], -4, (LONG)heard);
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
    }
    queue("empty", 0x4FF);
    PostMessageA(tree[LONE], 0x401, 1, 2);
    queue("posted", 0x4FF);
    queue("posted.other_flag", 0x10);
    queue("posted.none", 0);
    PostMessageA(tree[LONE], 0x402, 3, 4);
    queue("posted.more", 0x8);
    PeekMessageA(&msg, NULL, 0, 0, 0);
    PostMessageA(tree[LONE], 0x403, 5, 6);
    queue("posted.peeked", 0x4FF);
    take("take.first");
    queue("taken.first", 0x4FF);
    take("take.second");
    take("take.third");
    take("take.none");
    queue("taken.all", 0x4FF);
    SetLastError(MARK);
    answer("extra.set", (DWORD)SetMessageExtraInfo(0x1234));
    answer("extra.get", (DWORD)GetMessageExtraInfo());
    answer("extra.again", (DWORD)SetMessageExtraInfo(0x5678));
    PostMessageA(tree[LONE], 0x404, 0, 0);
    take("extra.taken");
    answer("sent", (DWORD)SendMessageA(tree[LONE], 0x400, 0, 0));
    answer("outside.reply", (DWORD)ReplyMessage(3));
    answer("thread.self", (DWORD)PostThreadMessageA(GetCurrentThreadId(), 0x405, 7, 8));
    queue("thread.self", 0x4FF);
    take("thread.taken");
    answer("thread.none", (DWORD)PostThreadMessageA(3, 0x405, 7, 8));
    answer("thread.zero", (DWORD)PostThreadMessageA(0, 0x405, 7, 8));
    answer("thread.high", (DWORD)PostThreadMessageA(GetCurrentThreadId(), 0x20405, 7, 8));
    take("thread.high");
    SetTimer(tree[LONE], 5, 10, NULL);
    Sleep(60);
    queue("timer", 0x4FF);
    take("timer.taken");
    KillTimer(tree[LONE], 5);
    queue("timer.after", 0x4FF);
    PostQuitMessage(6);
    queue("quit", 0x4FF);
    take("quit.taken");
    queue("quit.after", 0x4FF);
    queue("bad", 0x8000);
    queue("bad.high", 0x10000);
    SetLastError(MARK);
    answer("double", GetDoubleClickTime());
    answer("caret_blink", GetCaretBlinkTime());
    for (i = 0; i < 7; i++) {
        DWORD fields[3] = {0xCCCCCCCCu, 0xCCCCCCCCu, 0xCCCCCCCCu};
        HANDLE brush;
        put("brush ");
        put_hex((DWORD)brushes[i]);
        put("\r\n");
        SetLastError(MARK);
        brush = GetSysColorBrush(brushes[i]);
        answer("  made", (DWORD)(brush != NULL));
        answer("  same", (DWORD)(brush == GetSysColorBrush(brushes[i])));
        if (brush != NULL) {
            answer("  size", GetObjectA(brush, 12, fields));
            put("  style=");
            put_hex(fields[0]);
            put(" color=");
            put_hex(fields[1]);
            put(" hatch=");
            put_hex(fields[2]);
            put("\r\n");
            answer("  delete", (DWORD)DeleteObject(brush));
            answer("  still", (DWORD)(brush == GetSysColorBrush(brushes[i])));
        }
    }
    put("msgstate: end\r\n");
    ExitProcess(42);
}
