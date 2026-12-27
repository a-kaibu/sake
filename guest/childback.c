/*
 * 別のスレッドから、隠れたフォームの隠れた子を兄弟の並びの下の端へ送る縦断シナリオ (user32 の SetWindowPos)。体験版 9ecf (吉里吉里2) の
 * 描く仕事のスレッドは、主スレッドの作った隠れたフォームの、ただ一つの子に SetWindowPos(子, HWND_BOTTOM, 0, 0, 0, 0,
 * SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE) を呼ぶ。
 *
 * もう下の端にいる子と、上にいる子、上の端へ動かす子について、呼んだ側の答えと最後のエラー、後の兄弟の並び、窓のスレッドの手続きへ届いた
 * メッセージ (呼んだ側を待たせる送信かを InSendMessage で) を書く。窓のスレッドは GetMessageA で待つ。WM_DWMNCRENDERINGCHANGED (0x31F)
 * は書かない: DWM の設定が変わると呼び出しと関係なく届き、CI の Windows では届く回と届かない回がある。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI InSendMessage(void);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);

#define MARK 1234u
#define WS_CHILD 0x40000000u
#define WS_FORM 0x06CF0000u
#define SWP_ORDER 0x13u
#define GW_HWNDNEXT 2u
#define GW_CHILD 5u
#define COUNT 3

static HWND form;
static HWND lone;
static HWND lone_form;
static HWND children[COUNT];
static HANDLE ready;
static int logging;

static void put_child(HWND hwnd) {
    static const char *const names[COUNT] = {"zero", "one", "two"};
    int i;
    for (i = 0; i < COUNT; i++) {
        if (children[i] == hwnd) {
            put(names[i]);
            return;
        }
    }
    put(hwnd == NULL ? "null" : hwnd == lone ? "lone" : hwnd == form ? "form" : hwnd == lone_form ? "lone_form" : hwnd == (HWND)1 ? "bottom" : "other");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (!logging || msg >= 0xC000u || msg == 0x003Du || msg == 0x007Fu || msg == 0x031Fu) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    put("  ");
    put_child(hwnd);
    put(" msg=");
    put_hex(msg);
    put(" sent=");
    put_hex((DWORD)InSendMessage());
    if (msg == 0x46 || msg == 0x47) {
        const DWORD *pos = (const DWORD *)lparam;
        int i;
        put(" after=");
        put_child((HWND)pos[1]);
        for (i = 2; i < 7; i++) {
            put(" ");
            put_hex(pos[i]);
        }
    }
    put("\r\n");
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    put("  result=");
    put_hex((DWORD)result);
    put("\r\n");
    return result;
}

static HWND child(HWND parent) {
    return CreateWindowExA(0, "SakeChildBack", "", WS_CHILD, 1, 2, 30, 40, parent, NULL, GetModuleHandleA(NULL), NULL);
}

static DWORD WINAPI owner(LPVOID parameter) {
    WNDCLASSA wc = {0, proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeChildBack"};
    MSG msg;
    int i;
    (void)parameter;
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    lone_form = CreateWindowExA(0, "SakeChildBack", "lone", WS_FORM, 26, 26, 200, 100, NULL, NULL, wc.instance, NULL);
    lone = child(lone_form);
    form = CreateWindowExA(0, "SakeChildBack", "form", WS_FORM, 26, 26, 200, 100, NULL, NULL, wc.instance, NULL);
    for (i = 0; i < COUNT; i++) {
        children[i] = child(form);
    }
    SetEvent(ready);
    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        DispatchMessageA(&msg);
    }
    return 0;
}

static void order(HWND parent) {
    HWND at;
    put("  order");
    for (at = GetWindow(parent, GW_CHILD); at != NULL; at = GetWindow(at, GW_HWNDNEXT)) {
        put(" ");
        put_child(at);
    }
    put("\r\n");
}

static void move(const char *name, HWND parent, HWND hwnd, HWND after) {
    BOOL answer;
    DWORD error;
    put(name);
    put("\r\n");
    logging = 1;
    SetLastError(MARK);
    answer = SetWindowPos(hwnd, after, 0, 0, 0, 0, SWP_ORDER);
    error = GetLastError();
    logging = 0;
    put("  answer=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(error);
    put("\r\n");
    order(parent);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childback: start\r\n");
    ready = CreateEventA(NULL, FALSE, FALSE, NULL);
    CreateThread(NULL, 0, owner, NULL, 0, NULL);
    WaitForSingleObject(ready, INFINITE);
    order(form);
    move("lone.bottom", lone_form, lone, (HWND)1);
    move("lone.top", lone_form, lone, NULL);
    move("first.bottom", form, children[0], (HWND)1);
    move("first.bottom.again", form, children[0], (HWND)1);
    move("first.top", form, children[0], NULL);
    move("first.top.again", form, children[0], NULL);
    put("childback: exit\r\n");
    ExitProcess(42);
}
