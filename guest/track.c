/*
 * マウスの離れの追跡の縦断シナリオ: SDL 1.2 の WM_MOUSEMOVE の処理が呼ぶ TrackMouseEvent (TME_LEAVE) と、
 * ポインタがウィンドウを出たときの WM_MOUSELEAVE。
 *
 * - ポインタが外にあるときの TME_LEAVE と、その後のメッセージ。
 * - ポインタが入ってからの TME_LEAVE と TME_QUERY、外へ出たときの WM_MOUSELEAVE、追跡が終わった後に
 *   出入りしたときのメッセージ。
 * - 大きさの違う TRACKMOUSEEVENT と、追跡していないときの TME_QUERY。
 *
 * ポインタは SetCursorPos で動かす。手続きはマウスのメッセージだけを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "input.h"

typedef struct {
    DWORD size;
    DWORD flags;
    HWND hwnd;
    DWORD hover;
} TRACKMOUSEEVENT;

IMPORT BOOL WINAPI TrackMouseEvent(TRACKMOUSEEVENT *event);

#define TME_LEAVE 0x00000002u
#define TME_QUERY 0x40000000u
#define WM_MOUSEHOVER 0x02A1u
#define WM_MOUSELEAVE 0x02A3u
#define MARK 1234u

static HWND window;
static HANDLE idle;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_MOUSEMOVE || msg == WM_MOUSELEAVE || msg == WM_MOUSEHOVER) {
        put("proc");
        put_value(" msg", msg);
        put_value(" wparam", (DWORD)wparam);
        put_value(" lparam", (DWORD)lparam);
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 入力が届くのを待ってから、列のメッセージを全て取り出して配る。 */
static void pump(const char *phase) {
    MSG msg;
    WaitForSingleObject(idle, 200);
    put(phase);
    put("\r\n");
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
}

static void track(const char *name, DWORD size, DWORD flags) {
    TRACKMOUSEEVENT event;
    event.size = size;
    event.flags = flags;
    event.hwnd = window;
    event.hover = 0xFFFFFFFFu;
    SetLastError(MARK);
    put_value(name, (DWORD)TrackMouseEvent(&event));
    put_value(" error", GetLastError());
    put("\r\n");
}

static void query(const char *name) {
    TRACKMOUSEEVENT event;
    event.size = sizeof(event);
    event.flags = TME_QUERY;
    event.hwnd = (HWND)0x1234;
    event.hover = 0x5678;
    SetLastError(MARK);
    put_value(name, (DWORD)TrackMouseEvent(&event));
    put_value(" error", GetLastError());
    put_value(" size", event.size);
    put_value(" flags", event.flags);
    put(event.hwnd == window ? " hwnd=self" : event.hwnd == NULL ? " hwnd=0" : event.hwnd == (HWND)0x1234 ? " hwnd=kept" : " hwnd=other");
    put_value(" hover", event.hover);
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    put("track: start\r\n");
    line("cursor.outside", (DWORD)SetCursorPos(10, 10));
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeTrack";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeTrack", "track", WS_POPUP, 100, 100, 200, 150, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    line("show", (DWORD)ShowWindow(window, SW_SHOWNORMAL));
    pump("after.show");
    /* 見せたメッセージを流してからでないと、Windows 実機は前面にせず (0)、ポインタも別のウィンドウへ行く。 */
    line("foreground", (DWORD)SetForegroundWindow(window));
    pump("after.foreground");

    query("query.idle");
    track("track.outside", sizeof(TRACKMOUSEEVENT), TME_LEAVE);
    pump("after.track.outside");
    query("query.outside");

    line("cursor.enter", (DWORD)SetCursorPos(150, 160));
    pump("after.enter");
    track("track.inside", sizeof(TRACKMOUSEEVENT), TME_LEAVE);
    query("query.inside");
    pump("after.track.inside");
    line("cursor.leave", (DWORD)SetCursorPos(300, 300));
    pump("after.leave");
    query("query.left");

    line("cursor.reenter", (DWORD)SetCursorPos(150, 160));
    pump("after.reenter");
    line("cursor.leave.again", (DWORD)SetCursorPos(300, 300));
    pump("after.leave.untracked");

    track("track.small", 8, TME_LEAVE);
    track("track.big", 20, TME_LEAVE);
    pump("after.bad");

    line("destroy", (DWORD)DestroyWindow(window));
    pump("after.destroy");
    put("track: exit\r\n");
    ExitProcess(42);
}
