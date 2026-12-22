/*
 * 応えないウィンドウの判定 (user32 の IsHungAppWindow)。隠れたウィンドウを一つずつ持つスレッドが、2.5 秒の所で一つずつ違うことをした後、
 * メッセージを取り出さずに待つ。元のスレッドが 4 秒・6.5 秒・9 秒の所で、それぞれのウィンドウの答えを書く。
 */
#include "wintree.h"

IMPORT BOOL WINAPI IsHungAppWindow(HWND hwnd);
IMPORT BOOL WINAPI GetMessageA(MSG *msg, HWND hwnd, UINT first, UINT last);
IMPORT BOOL WINAPI WaitMessage(void);
IMPORT DWORD WINAPI MsgWaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD timeout, DWORD mask);
IMPORT HANDLE WINAPI CreateThread(void *security, DWORD stack, DWORD(WINAPI *start)(void *), void *param, DWORD flags, DWORD *id);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL initial, LPCSTR name);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD timeout);
IMPORT void WINAPI Sleep(DWORD milliseconds);

enum { IDLE, LATE, PEEK_NONE, PEEK_KEEP, PEEK_TAKE, GET_ONE, SEND_OWN, WAIT_GET, WAIT_MESSAGE, WAIT_OBJECTS, WAIT_SHORT, CALLED, WORKERS };

static const char *const did[WORKERS] = {"idle",     "late",     "peek_none",    "peek_keep",    "peek_take",  "get_one",
                                         "send_own", "wait_get", "wait_message", "wait_objects", "wait_short", "called"};
static HWND own[WORKERS];
static HANDLE never;

static DWORD WINAPI worker(void *param) {
    int kind = (int)param;
    MSG msg;
    if (kind == LATE) {
        Sleep(2500);
    }
    own[kind] = planted(0, WS_POPUP, 0, 0, 50, 50, NULL);
    if (kind != LATE) {
        Sleep(2500);
    }
    switch (kind) {
    case PEEK_NONE:
        PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE);
        break;
    case PEEK_KEEP:
        PostMessageA(own[kind], WM_APP, 0, 0);
        PeekMessageA(&msg, NULL, 0, 0, 0);
        break;
    case PEEK_TAKE:
        PostMessageA(own[kind], WM_APP, 0, 0);
        PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE);
        break;
    case GET_ONE:
        PostMessageA(own[kind], WM_APP, 0, 0);
        GetMessageA(&msg, NULL, 0, 0);
        break;
    case SEND_OWN:
        SendMessageA(own[kind], WM_APP, 0, 0);
        break;
    case WAIT_GET:
        GetMessageA(&msg, NULL, 0, 0);
        break;
    case WAIT_MESSAGE:
        WaitMessage();
        break;
    case WAIT_OBJECTS:
        MsgWaitForMultipleObjects(1, &never, 0, 0xFFFFFFFFu, 0xFF);
        break;
    case WAIT_SHORT:
        MsgWaitForMultipleObjects(1, &never, 0, 10, 0xFF);
        break;
    case CALLED:
        PostMessageA(own[kind], WM_APP, 0, 0);
        DefWindowProcA(own[kind], WM_APP, 0, 0);
        break;
    default:
        break;
    }
    WaitForSingleObject(never, 0xFFFFFFFFu);
    return 0;
}

static void asked(const char *name) {
    int i;
    put(name);
    for (i = 0; i < WORKERS; i++) {
        BOOL got;
        DWORD error;
        SetLastError(MARK);
        got = IsHungAppWindow(own[i]);
        error = GetLastError();
        put(" ");
        put(did[i]);
        put("=");
        put_hex((DWORD)got);
        if (error != MARK) {
            put(" error=");
            put_hex(error);
        }
    }
    put("\r\n");
}

void entry(void) {
    MSG msg;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    put("hungwin: start\r\n");
    never = CreateEventA(NULL, 1, 0, NULL);
    for (i = 0; i < WORKERS; i++) {
        CreateThread(NULL, 0, worker, (void *)i, 0, NULL);
    }
    Sleep(4000);
    asked("4000");
    Sleep(2500);
    asked("6500");
    Sleep(2500);
    asked("9000");
    PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE);
    SetLastError(MARK);
    put(IsHungAppWindow(tree[TOP]) ? "own=hung" : "own=answers");
    SetLastError(MARK);
    put(IsHungAppWindow(tree[LEFT]) ? " child=hung" : " child=answers");
    SetLastError(MARK);
    put(IsHungAppWindow(tree[GONE]) ? " gone=hung error=" : " gone=answers error=");
    put_hex(GetLastError());
    SetLastError(MARK);
    put(IsHungAppWindow(NULL) ? " null=hung error=" : " null=answers error=");
    put_hex(GetLastError());
    put("\r\nhungwin: end\r\n");
    ExitProcess(42);
}
