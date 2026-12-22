/*
 * ShutdownBlockReasonCreate・ShutdownBlockReasonDestroy (user32)。体験版 c02c の Inno Setup の子 trial.tmp は終わり際に
 * ShutdownBlockReasonDestroy を呼ぶ。
 *
 * 親の無い隠れた STATIC (guest/ovlstatic.c と同じ様式 0、大きさ 0) で、理由を作る前の Destroy、Create、二度目の Create、
 * Destroy、二度目の Destroy と、NULL のウィンドウ、壊したウィンドウでの Create・Destroy の戻り値と最後のエラーを書く。
 * 呼ぶ前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI ShutdownBlockReasonCreate(HWND hwnd, const unsigned short *reason);
IMPORT BOOL WINAPI ShutdownBlockReasonDestroy(HWND hwnd);

#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static const unsigned short reason[] = {'s', 'e', 't', 'u', 'p', 0};

static void destroy_reason(const char *name, HWND hwnd) {
    BOOL got;
    SetLastError(MARK);
    got = ShutdownBlockReasonDestroy(hwnd);
    put(name);
    put_value(" returned", (DWORD)got);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void create_reason(const char *name, HWND hwnd) {
    BOOL got;
    SetLastError(MARK);
    got = ShutdownBlockReasonCreate(hwnd, reason);
    put(name);
    put_value(" returned", (DWORD)got);
    put_value(" error", GetLastError());
    put("\r\n");
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shutblock: start\r\n");
    window = CreateWindowExA(0, "STATIC", "shutblock", 0, 0, 0, 0, 0, NULL, NULL, module, NULL);
    line("window.nonzero", window != NULL);
    destroy_reason("destroy.before", window);
    create_reason("create", window);
    create_reason("create.again", window);
    destroy_reason("destroy", window);
    destroy_reason("destroy.again", window);
    create_reason("create.null", NULL);
    destroy_reason("destroy.null", NULL);
    DestroyWindow(window);
    create_reason("create.destroyed", window);
    destroy_reason("destroy.destroyed", window);
    put("shutblock: end\r\n");
    ExitProcess(42);
}
