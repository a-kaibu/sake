/*
 * 別のスレッドの GetGUIThreadInfo (user32) と、像のある・灰色の・負の大きさの挿入点の長方形。
 * ウィンドウの関数を呼ぶ前のスレッド、ウィンドウを作った後、終わった後のスレッドを問い、番号 0 (前面のスレッド) も問う。
 */
#include "wintree.h"

IMPORT BOOL WINAPI GetGUIThreadInfo(DWORD thread, DWORD *info);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI CreateCaret(HWND hwnd, HANDLE bitmap, int cx, int cy);
IMPORT BOOL WINAPI SetCaretPos(int x, int y);
IMPORT HANDLE WINAPI CreateBitmap(int cx, int cy, UINT planes, UINT bits, const void *data);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT HANDLE WINAPI CreateThread(void *security, DWORD stack, DWORD(WINAPI *start)(void *), void *param, DWORD flags, DWORD *id);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL initial, LPCSTR name);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD timeout);

static HANDLE ready;
static HANDLE resume;

static DWORD WINAPI worker(void *param) {
    (void)param;
    SetEvent(ready);
    WaitForSingleObject(resume, 0xFFFFFFFFu);
    tree[GONE] = planted(0, WS_POPUP, 0, 0, 10, 10, NULL);
    CreateCaret(tree[GONE], NULL, 2, 5);
    SetCaretPos(3, 4);
    SetEvent(ready);
    WaitForSingleObject(resume, 0xFFFFFFFFu);
    return 0;
}

static void state(const char *name, DWORD thread) {
    DWORD fields[12];
    BOOL got;
    DWORD error;
    int i;
    for (i = 1; i < 12; i++) {
        fields[i] = 0;
    }
    fields[0] = 48;
    SetLastError(MARK);
    got = GetGUIThreadInfo(thread, fields);
    error = GetLastError();
    put(name);
    put(" got=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put(" flags=");
    put_hex(fields[1]);
    for (i = 2; i < 8; i++) {
        put(" ");
        put(named((HWND)fields[i]));
    }
    for (i = 8; i < 12; i++) {
        put(" ");
        put_hex(fields[i]);
    }
    put("\r\n");
}

void entry(void) {
    HANDLE bitmap;
    HANDLE thread;
    DWORD other = 0;
    DWORD self = GetCurrentThreadId();
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    tree[GONE] = NULL;
    put("threadinfo: start\r\n");
    CreateCaret(tree[LONE], (HANDLE)1, 4, 6);
    state("caret.gray", self);
    bitmap = CreateBitmap(5, 7, 1, 1, NULL);
    CreateCaret(tree[LONE], bitmap, 3, 3);
    state("caret.bitmap", self);
    DeleteObject(bitmap);
    state("caret.deleted", self);
    CreateCaret(tree[LONE], NULL, -3, -4);
    state("caret.negative", self);
    CreateCaret(tree[LONE], NULL, 0, 9);
    state("caret.thin", self);
    ready = CreateEventA(NULL, 0, 0, NULL);
    resume = CreateEventA(NULL, 0, 0, NULL);
    thread = CreateThread(NULL, 0, worker, NULL, 0, &other);
    WaitForSingleObject(ready, 0xFFFFFFFFu);
    state("other.plain", other);
    SetEvent(resume);
    WaitForSingleObject(ready, 0xFFFFFFFFu);
    state("other.window", other);
    SetEvent(resume);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    state("other.gone", other);
    ShowWindow(tree[LONE], 5);
    state("self.shown", self);
    state("zero", 0);
    put("threadinfo: end\r\n");
    ExitProcess(42);
}
