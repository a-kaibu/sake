/*
 * サービス制御マネージャーの関数 (advapi32 の OpenSCManager、OpenService、CloseServiceHandle と、サービスでない
 * プロセスから呼ぶサービスの側の関数)。戻り値の有無と最後のエラーを書く。
 */
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    DWORD type, state, accepted, exit_code, service_exit_code, check_point, wait_hint;
} STATUS;

typedef struct {
    char *name;
    void(WINAPI *entry)(DWORD count, char **arguments);
} ENTRY;

IMPORT void *WINAPI OpenSCManagerA(const char *machine, const char *database, DWORD access);
IMPORT void *WINAPI OpenSCManagerW(const WCHAR *machine, const WCHAR *database, DWORD access);
IMPORT void *WINAPI OpenServiceA(void *manager, const char *name, DWORD access);
IMPORT void *WINAPI OpenServiceW(void *manager, const WCHAR *name, DWORD access);
IMPORT void *WINAPI CreateServiceA(void *manager, const char *name, const char *display, DWORD access, DWORD type, DWORD start, DWORD control, const char *path, const char *group, DWORD *tag, const char *dependencies, const char *account, const char *password);
IMPORT void *WINAPI CreateServiceW(void *manager, const WCHAR *name, const WCHAR *display, DWORD access, DWORD type, DWORD start, DWORD control, const WCHAR *path, const WCHAR *group, DWORD *tag, const WCHAR *dependencies, const WCHAR *account, const WCHAR *password);
IMPORT BOOL WINAPI StartServiceW(void *service, DWORD count, const WCHAR **arguments);
IMPORT BOOL WINAPI StartServiceCtrlDispatcherW(const ENTRY *table);
IMPORT void *WINAPI RegisterServiceCtrlHandlerW(const WCHAR *name, void *handler);
IMPORT BOOL WINAPI CloseServiceHandle(void *handle);
IMPORT BOOL WINAPI QueryServiceStatus(void *service, STATUS *status);
IMPORT BOOL WINAPI QueryServiceStatusEx(void *service, DWORD level, void *buffer, DWORD size, DWORD *needed);
IMPORT BOOL WINAPI ControlService(void *service, DWORD control, STATUS *status);
IMPORT BOOL WINAPI DeleteService(void *service);
IMPORT BOOL WINAPI StartServiceA(void *service, DWORD count, const char **arguments);
IMPORT BOOL WINAPI SetServiceStatus(void *handle, STATUS *status);
IMPORT BOOL WINAPI StartServiceCtrlDispatcherA(const ENTRY *table);
IMPORT void *WINAPI RegisterServiceCtrlHandlerA(const char *name, void *handler);

#define MARK 1234u
#define GARBAGE ((void *)0x12345678)

static void result(const char *name, DWORD made) {
    DWORD error = GetLastError();
    put(name);
    put(" ");
    put_hex(made);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void open(const char *name, const char *machine, const char *database, DWORD access) {
    void *manager;
    SetLastError(MARK);
    manager = OpenSCManagerA(machine, database, access);
    result(name, manager != 0);
    if (manager != 0) {
        CloseServiceHandle(manager);
    }
}

static void service(void *manager, const char *label, const char *name, DWORD access) {
    void *made;
    SetLastError(MARK);
    made = OpenServiceA(manager, name, access);
    result(label, made != 0);
    if (made != 0) {
        CloseServiceHandle(made);
    }
}

static void accesses(void) {
    open("open.0", 0, 0, 0);
    open("open.connect", 0, 0, 1);
    open("open.create", 0, 0, 2);
    open("open.enumerate", 0, 0, 4);
    open("open.lock", 0, 0, 8);
    open("open.query_lock", 0, 0, 0x10);
    open("open.boot", 0, 0, 0x20);
    open("open.delete", 0, 0, 0x10000);
    open("open.read_control", 0, 0, 0x20000);
    open("open.write_dac", 0, 0, 0x40000);
    open("open.all", 0, 0, 0xF003F);
    open("open.generic_read", 0, 0, 0x80000000u);
    open("open.generic_write", 0, 0, 0x40000000u);
    open("open.generic_execute", 0, 0, 0x20000000u);
    open("open.generic_all", 0, 0, 0x10000000u);
    open("open.maximum", 0, 0, 0x02000000u);
    open("open.undefined", 0, 0, 0x40);
    open("open.system_security", 0, 0, 0x01000000u);
}

static void WINAPI main_entry(DWORD count, char **arguments) {
    (void)count;
    (void)arguments;
}

void entry(void) {
    static char long_name[300];
    static char own[] = "sake_none";
    static const WCHAR active[] = {'S', 'e', 'r', 'v', 'i', 'c', 'e', 's', 'A', 'c', 't', 'i', 'v', 'e', 0};
    static const WCHAR absent[] = {'s', 'a', 'k', 'e', '_', 'n', 'o', 'n', 'e', 0};
    ENTRY table[2];
    STATUS status;
    unsigned char buffer[64];
    DWORD needed;
    void *manager;
    void *second;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    accesses();
    open("machine.empty", "", 0, 1);
    open("database.active", 0, "ServicesActive", 1);
    open("database.active_case", 0, "servicesactive", 1);
    open("database.failed", 0, "ServicesFailed", 1);
    open("database.empty", 0, "", 1);
    open("database.bogus", 0, "bogus", 1);
    SetLastError(MARK);
    manager = OpenSCManagerW(0, active, 1);
    result("open.wide", manager != 0);
    service(manager, "service.absent", "sake_none", 4);
    service(manager, "service.absent_all", "sake_none", 0xF01FF);
    service(manager, "service.absent_none", "sake_none", 0);
    service(manager, "service.empty", "", 4);
    service(manager, "service.null", 0, 4);
    service(manager, "service.slash", "sake/none", 4);
    service(manager, "service.backslash", "sake\\none", 4);
    service(manager, "service.space", "sake none", 4);
    for (i = 0; i < 256; i++) {
        long_name[i] = 'a';
    }
    service(manager, "service.256", long_name, 4);
    long_name[256] = 'a';
    service(manager, "service.257", long_name, 4);
    service(GARBAGE, "service.garbage", "sake_none", 4);
    service(0, "service.null_manager", "sake_none", 4);
    service(0, "service.null_both", 0, 4);
    SetLastError(MARK);
    result("service.wide", OpenServiceW(manager, absent, 4) != 0);
    result("create.connect_only", CreateServiceA(manager, "sake_none", "sake none", 0xF01FF, 0x10, 3, 1, "C:\\sake_none.exe", 0, 0, 0, 0, 0) != 0);
    result("create.null_name", CreateServiceA(manager, 0, 0, 0xF01FF, 0x10, 3, 1, "C:\\sake_none.exe", 0, 0, 0, 0, 0) != 0);
    result("create.garbage", CreateServiceA(GARBAGE, "sake_none", 0, 0xF01FF, 0x10, 3, 1, "C:\\sake_none.exe", 0, 0, 0, 0, 0) != 0);
    result("create.wide", CreateServiceW(manager, absent, 0, 0xF01FF, 0x10, 3, 1, absent, 0, 0, 0, 0, 0) != 0);
    result("start.wide", (DWORD)StartServiceW(0, 0, 0));
    result("query.manager", (DWORD)QueryServiceStatus(manager, &status));
    result("query.null", (DWORD)QueryServiceStatus(0, &status));
    result("query.garbage", (DWORD)QueryServiceStatus(GARBAGE, &status));
    result("query_ex.null", (DWORD)QueryServiceStatusEx(0, 0, buffer, sizeof(buffer), &needed));
    result("query_ex.manager", (DWORD)QueryServiceStatusEx(manager, 0, buffer, sizeof(buffer), &needed));
    result("control.null", (DWORD)ControlService(0, 1, &status));
    result("control.manager", (DWORD)ControlService(manager, 1, &status));
    result("delete.null", (DWORD)DeleteService(0));
    result("delete.manager", (DWORD)DeleteService(manager));
    result("start.null", (DWORD)StartServiceA(0, 0, 0));
    result("start.manager", (DWORD)StartServiceA(manager, 0, 0));
    second = OpenSCManagerA(0, 0, 1);
    line("second.distinct", second != manager);
    SetLastError(MARK);
    result("close.second", (DWORD)CloseServiceHandle(second));
    result("close.twice", (DWORD)CloseServiceHandle(second));
    result("close.null", (DWORD)CloseServiceHandle(0));
    result("close.garbage", (DWORD)CloseServiceHandle(GARBAGE));
    result("close.process", (DWORD)CloseServiceHandle((void *)-1));
    second = OpenSCManagerA(0, 0, 1);
    SetLastError(MARK);
    result("close_handle.manager", (DWORD)CloseHandle(second));
    result("close.after_close_handle", (DWORD)CloseServiceHandle(second));
    result("close.manager", (DWORD)CloseServiceHandle(manager));
    service(manager, "service.closed", "sake_none", 4);

    status.type = 0x10;
    status.state = 4;
    status.accepted = 1;
    status.exit_code = 0;
    status.service_exit_code = 0;
    status.check_point = 0;
    status.wait_hint = 0;
    SetLastError(MARK);
    result("set_status.null", (DWORD)SetServiceStatus(0, &status));
    result("handler", RegisterServiceCtrlHandlerA("sake_none", (void *)main_entry) != 0);
    SetLastError(MARK);
    result("handler.other", RegisterServiceCtrlHandlerA("EventLog", (void *)main_entry) != 0);
    SetLastError(MARK);
    result("handler.wide_first", RegisterServiceCtrlHandlerW(absent, (void *)main_entry) != 0);
    table[0].name = own;
    table[0].entry = main_entry;
    table[1].name = 0;
    table[1].entry = 0;
    SetLastError(MARK);
    result("dispatcher", (DWORD)StartServiceCtrlDispatcherA(table));
    result("dispatcher.again", (DWORD)StartServiceCtrlDispatcherA(table));
    result("dispatcher.wide", (DWORD)StartServiceCtrlDispatcherW(table));
    result("handler.wide", RegisterServiceCtrlHandlerW(absent, (void *)main_entry) != 0);
    result("handler.after", RegisterServiceCtrlHandlerA("sake_none", (void *)main_entry) != 0);
    ExitProcess(42);
}
