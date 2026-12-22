/*
 * CreateWindowExA が WM_CREATE の後で最後のエラーを 0 にする条件のうち、先に作った後のウィンドウへ子を足していたとき
 * (guest/createkids.c は子を WM_CREATE の中だけで作る)。
 *
 * - outside: 作り終えたウィンドウへ足した子の作成の後。inside: その後で、WM_CREATE の中で子を作るウィンドウの作成の後。
 */
#include "out.h"
#include "user.h"

IMPORT LRESULT WINAPI DefDlgProcA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HWND WINAPI GetActiveWindow(void);

#define MARK 1234u
#define CLASS_NAME "SakeCreateKids"
#define PLAIN 0
#define CHILD 1
#define CAPTION 0x00400000u

static int action;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0001u) {
        if (action == CHILD) {
            CreateWindowExA(0, "BUTTON", NULL, 0x50010000u, 10, 10, 60, 24, hwnd, (HMENU)100, GetModuleHandleA(NULL), NULL);
        }
        SetLastError(MARK);
        return 0;
    }
    return DefDlgProcA(hwnd, msg, wparam, lparam);
}

static HWND make(const char *name, DWORD style, int kind) {
    HWND made;
    DWORD error;
    action = kind;
    SetLastError(MARK);
    made = CreateWindowExA(0, CLASS_NAME, CLASS_NAME, style, 40, 40, 300, 150, NULL, NULL, GetModuleHandleA(NULL), NULL);
    error = GetLastError();
    put(name);
    put(" made=");
    put_hex(made != NULL);
    put(" error=");
    put_hex(error);
    put(" active=");
    put_hex(made != NULL && GetActiveWindow() == made);
    put("\r\n");
    return made;
}

void entry(void) {
    WNDCLASSA wc;
    HWND other;
    HWND child;
    DWORD error;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("createkids: start\r\n");
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 30;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    put("class=");
    put_hex(RegisterClassA(&wc) != 0);
    put("\r\n");
    other = make("plain", CAPTION, PLAIN);
    SetLastError(MARK);
    child = CreateWindowExA(0, "BUTTON", NULL, 0x50010000u, 10, 10, 60, 24, other, (HMENU)100, GetModuleHandleA(NULL), NULL);
    error = GetLastError();
    put("outside made=");
    put_hex(child != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
    DestroyWindow(make("inside", CAPTION, CHILD));
    DestroyWindow(make("inside.again", CAPTION, CHILD));
    DestroyWindow(other);
    put("createkids: exit\r\n");
    ExitProcess(42);
}
