/*
 * サービスのハンドルを受ける設定と記述子の関数 (advapi32)。マネージャーと NULL のハンドルを渡し、戻り値と最後のエラーを書く。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT void *WINAPI OpenSCManagerA(const char *machine, const char *database, DWORD access);
IMPORT BOOL WINAPI CloseServiceHandle(void *handle);
IMPORT BOOL WINAPI QueryServiceConfigA(void *service, void *buffer, DWORD size, DWORD *needed);
IMPORT BOOL WINAPI QueryServiceConfigW(void *service, void *buffer, DWORD size, DWORD *needed);
IMPORT BOOL WINAPI QueryServiceConfig2W(void *service, DWORD level, void *buffer, DWORD size, DWORD *needed);
IMPORT BOOL WINAPI ChangeServiceConfigA(void *service, DWORD type, DWORD start, DWORD control, const char *path, const char *group, DWORD *tag, const char *dependencies, const char *account, const char *password, const char *display);
IMPORT BOOL WINAPI ChangeServiceConfigW(void *service, DWORD type, DWORD start, DWORD control, const WCHAR *path, const WCHAR *group, DWORD *tag, const WCHAR *dependencies, const WCHAR *account, const WCHAR *password, const WCHAR *display);
IMPORT BOOL WINAPI ChangeServiceConfig2A(void *service, DWORD level, void *information);
IMPORT BOOL WINAPI ChangeServiceConfig2W(void *service, DWORD level, void *information);
IMPORT BOOL WINAPI QueryServiceObjectSecurity(void *service, DWORD information, void *descriptor, DWORD size, DWORD *needed);
IMPORT BOOL WINAPI SetServiceObjectSecurity(void *service, DWORD information, void *descriptor);

#define MARK 1234u
#define NONE 0xFFFFFFFFu

static void result(const char *name, BOOL made) {
    DWORD error = GetLastError();
    put(name);
    put(" ");
    put_hex((DWORD)made);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static unsigned char buffer[256];
static DWORD needed;

static void all(void *handle) {
    static char *description = 0;
    SetLastError(MARK);
    result("query_a", QueryServiceConfigA(handle, buffer, sizeof(buffer), &needed));
    result("query_w", QueryServiceConfigW(handle, buffer, sizeof(buffer), &needed));
    result("query2", QueryServiceConfig2W(handle, 1, buffer, sizeof(buffer), &needed));
    result("change_a", ChangeServiceConfigA(handle, NONE, NONE, NONE, 0, 0, 0, 0, 0, 0, 0));
    result("change_w", ChangeServiceConfigW(handle, NONE, NONE, NONE, 0, 0, 0, 0, 0, 0, 0));
    result("change2_a", ChangeServiceConfig2A(handle, 1, &description));
    result("change2_w", ChangeServiceConfig2W(handle, 1, &description));
    result("query_security", QueryServiceObjectSecurity(handle, 4, buffer, sizeof(buffer), &needed));
    result("set_security", SetServiceObjectSecurity(handle, 4, buffer));
    {
        static unsigned char valid[28] = {1, 0, 4, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 20, 0, 0, 0, 2, 0, 8, 0, 0, 0, 0, 0};
        SetLastError(MARK);
        result("set_security.valid", SetServiceObjectSecurity(handle, 4, valid));
    }
    line("needed", needed);
}

void entry(void) {
    void *manager;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    manager = OpenSCManagerA(0, 0, 1);
    line("manager", manager != 0);
    all(manager);
    all(0);
    CloseServiceHandle(manager);
    ExitProcess(42);
}
