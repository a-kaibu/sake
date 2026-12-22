/*
 * 応えないウィンドウの判定 (user32 の IsHungAppWindow)。見えるウィンドウと隠れたウィンドウを持つ別のスレッドが、メッセージを取り出さずに
 * 待つ間の答えを、待った時間ごとに書く。送った・積んだメッセージの有無、取り出した後、自分のスレッドのウィンドウも。
 */
#include "wintree.h"

IMPORT BOOL WINAPI IsHungAppWindow(HWND hwnd);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT HANDLE WINAPI CreateThread(void *security, DWORD stack, DWORD(WINAPI *start)(void *), void *param, DWORD flags, DWORD *id);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL initial, LPCSTR name);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD timeout);
IMPORT void WINAPI Sleep(DWORD milliseconds);

static HWND other[2];
static HANDLE ready;
static HANDLE resume;
static HANDLE pumped;

static DWORD WINAPI worker(void *param) {
    MSG msg;
    (void)param;
    other[0] = planted(0, WS_POPUP, 0, 0, 50, 50, NULL);
    other[1] = planted(0, WS_POPUP, 60, 0, 50, 50, NULL);
    ShowWindow(other[1], 4);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    SetEvent(ready);
    WaitForSingleObject(resume, 0xFFFFFFFFu);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    SetEvent(pumped);
    WaitForSingleObject(resume, 0xFFFFFFFFu);
    return 0;
}

static void asked(const char *name) {
    HWND from[3];
    static const char *const of[3] = {" hidden=", " shown=", " own="};
    int i;
    from[0] = other[0];
    from[1] = other[1];
    from[2] = tree[TOP];
    put(name);
    for (i = 0; i < 3; i++) {
        BOOL got;
        SetLastError(MARK);
        got = IsHungAppWindow(from[i]);
        put(of[i]);
        put_hex((DWORD)got);
        put(" error=");
        put_hex(GetLastError());
    }
    put("\r\n");
}

void entry(void) {
    plant();
    put("hungwin: start\r\n");
    ready = CreateEventA(NULL, 0, 0, NULL);
    resume = CreateEventA(NULL, 0, 0, NULL);
    pumped = CreateEventA(NULL, 0, 0, NULL);
    CreateThread(NULL, 0, worker, NULL, 0, NULL);
    WaitForSingleObject(ready, 0xFFFFFFFFu);
    asked("ready");
    Sleep(4000);
    asked("four");
    Sleep(2500);
    asked("six");
    PostMessageA(other[0], WM_APP, 0, 0);
    PostMessageA(other[1], WM_APP, 0, 0);
    PostMessageA(tree[TOP], WM_APP, 0, 0);
    asked("posted");
    Sleep(4000);
    asked("posted.four");
    Sleep(2500);
    asked("posted.six");
    SetEvent(resume);
    WaitForSingleObject(pumped, 0xFFFFFFFFu);
    asked("pumped");
    put("hungwin: end\r\n");
    ExitProcess(42);
}
