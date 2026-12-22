/*
 * WindowFromPoint の縦断シナリオ (体験版 35b2 の Unity が毎フレーム使う): 当たりのウィンドウの手続きへ届くメッセージ、
 * WM_NCHITTEST の答えの効き方、別のスレッドのウィンドウ。
 *
 * RegisterDeviceNotificationW の種類と大きさと旗も書く。
 */
#include "frompt.h"
#include "ontop.h"

IMPORT HANDLE WINAPI RegisterDeviceNotificationW(HANDLE to, void *filter, DWORD flags);

static HANDLE go, up;

static DWORD WINAPI peer(LPVOID parameter) {
    MSG msg;
    (void)parameter;
    second = make("second", WS_POPUP, 400, 100, 50, 50, NULL);
    ShowWindow(second, 1);
    SetEvent(up);
    while (WaitForSingleObject(go, 10) != 0) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
    }
    return 0;
}

static void notify(const char *name, DWORD size, DWORD type, DWORD flags) {
    DWORD filter[32];
    HANDLE got;
    UINT i;
    for (i = 0; i < 32; i++) {
        filter[i] = 0;
    }
    filter[0] = size;
    filter[1] = type;
    SetLastError(1234u);
    got = RegisterDeviceNotificationW(window, filter, flags);
    put(name);
    word(" size", size);
    word(" type", type);
    word(" flags", flags);
    word(" some", got != NULL);
    word(" error", GetLastError());
    put("\r\n");
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    go = CreateEventA(NULL, TRUE, FALSE, NULL);
    up = CreateEventA(NULL, TRUE, FALSE, NULL);
    start("frompt");
    CreateThread(NULL, 0, peer, NULL, 0, NULL);
    WaitForSingleObject(up, 5000);
    window = make("window", WS_POPUP, 100, 100, 200, 200, NULL);
    ShowWindow(window, 1);
    settle();
    on_top(window, 150, 250);
    on_top(second, 410, 110);
    settle();
    from("client", 150, 250);
    answer = 2;
    from("caption", 150, 250);
    answer = 0;
    from("nowhere", 150, 250);
    answer = -2;
    from("error", 150, 250);
    answer = -1;
    from("transparent", 150, 250);
    answer = 1;
    from("second", 410, 110);
    for (i = 0; i < 8; i++) {
        if (i != 6) {
            notify("notify.type", 32, i, 0);
        }
    }
    notify("notify.size", 0, 5, 0);
    notify("notify.size", 3, 5, 0);
    notify("notify.size", 12, 5, 0);
    notify("notify.size", 100, 5, 0);
    notify("notify.size", 0x7FFFFFFF, 5, 0);
    notify("notify.flags", 32, 5, 3);
    notify("notify.flags", 32, 5, 16);
    SetEvent(go);
    put("frompt: end\r\n");
    ExitProcess(42);
}
