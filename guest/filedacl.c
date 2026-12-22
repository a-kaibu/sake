/*
 * ファイルの保護の記述 (GetFileSecurityW・SetFileSecurityW)、特権の名前と調整、デバイスへの制御。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD low;
    LONG high;
} Luid;
typedef struct {
    DWORD count;
    Luid luid;
    DWORD attributes;
} Privilege;

IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI DeviceIoControl(HANDLE device, DWORD code, void *in, DWORD in_size, void *out_at, DWORD out_size,
                                   DWORD *count, void *overlapped);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

static BOOL(WINAPI *get_security)(const WCHAR *name, DWORD wanted, void *into, DWORD size, DWORD *needed);
static BOOL(WINAPI *set_security)(const WCHAR *name, DWORD wanted, void *from);
static BOOL(WINAPI *lookup)(const WCHAR *system, const WCHAR *name, Luid *luid);
static BOOL(WINAPI *adjust)(HANDLE token, BOOL disable, Privilege *wanted, DWORD size, Privilege *old, DWORD *needed);
static BOOL(WINAPI *open_token)(HANDLE process, DWORD access, HANDLE *token);

#define SENTINEL 0x1234u
static DWORD words[256];

static void tell(const char *name, DWORD value) {
    DWORD error = GetLastError();
    line(name, value);
    line(" error", error);
    SetLastError(SENTINEL);
}

static void clear(void) {
    int i;
    for (i = 0; i < 256; i++) {
        words[i] = 0xCDCDCDCDu;
    }
    SetLastError(SENTINEL);
}

static void security(void) {
    static const DWORD KINDS[] = {0, 1, 2, 4, 7, 8, 16};
    DWORD i;
    DWORD needed;
    CloseHandle(CreateFileA("filesec.tmp", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL));
    for (i = 0; i < sizeof(KINDS) / sizeof(KINDS[0]); i++) {
        clear();
        needed = 0x77;
        line("security.kind", KINDS[i]);
        tell("security.small", (DWORD)get_security(L"filesec.tmp", KINDS[i], words, 0, &needed));
        line(" needed", needed);
        clear();
        needed = 0x77;
        tell("security.whole", (DWORD)get_security(L"filesec.tmp", KINDS[i], words, sizeof words, &needed));
        line(" needed", needed);
        line(" head", words[0]);
        line(" owner", words[1]);
        line(" group", words[2]);
        line(" sacl", words[3]);
        line(" dacl", words[4]);
        tell("security.set", (DWORD)set_security(L"filesec.tmp", KINDS[i], words));
    }
    clear();
    needed = 0x77;
    tell("security.missing", (DWORD)get_security(L"filesec.none", 4, words, sizeof words, &needed));
    line(" needed", needed);
    tell("security.set.missing", (DWORD)set_security(L"filesec.none", 4, words));
    get_security(L".", 4, words, sizeof words, &needed);
    SetLastError(SENTINEL);
    tell("security.directory", (DWORD)get_security(L".", 4, words, sizeof words, &needed));
    line(" head", words[0]);
}

static void privileges(void) {
    static const WCHAR *const NAMES[] = {L"SeSecurityPrivilege", L"SeCreateSymbolicLinkPrivilege", L"SeRestorePrivilege",
                                         L"SeBackupPrivilege", L"SeLockMemoryPrivilege", L"SeDebugPrivilege",
                                         L"SeChangeNotifyPrivilege", L"seshutdownprivilege", L"SeNothing", L""};
    DWORD i;
    HANDLE token = NULL;
    for (i = 0; i < sizeof(NAMES) / sizeof(NAMES[0]); i++) {
        Privilege one;
        one.count = 1;
        one.luid.low = 0x77;
        one.luid.high = 0x77;
        one.attributes = 2;
        SetLastError(SENTINEL);
        line("privilege", i);
        tell("lookup", (DWORD)lookup(NULL, NAMES[i], &one.luid));
        line(" low", one.luid.low);
        line(" high", (DWORD)one.luid.high);
        if (one.luid.low != 0x77) {
            open_token(GetCurrentProcess(), 0x28, &token);
            SetLastError(SENTINEL);
            tell("adjust", (DWORD)adjust(token, FALSE, &one, 0, NULL, NULL));
            CloseHandle(token);
        }
    }
    open_token(GetCurrentProcess(), 8, &token);
    SetLastError(SENTINEL);
    {
        Privilege one = {1, {23, 0}, 2};
        tell("adjust.query", (DWORD)adjust(token, FALSE, &one, 0, NULL, NULL));
        CloseHandle(token);
        SetLastError(SENTINEL);
        tell("adjust.null", (DWORD)adjust(NULL, FALSE, &one, 0, NULL, NULL));
    }
}

static void control(const char *name, HANDLE file, DWORD code, DWORD in_size, DWORD out_size) {
    DWORD count = 0x77;
    clear();
    tell(name, (DWORD)DeviceIoControl(file, code, in_size ? words : NULL, in_size, out_size ? words : NULL, out_size, &count, NULL));
    line(" count", count);
}

static void controls(void) {
    HANDLE file = CreateFileA("filesec.tmp", GENERIC_READ | GENERIC_WRITE, 7, NULL, OPEN_EXISTING, 0, NULL);
    HANDLE event = CreateEventA(NULL, FALSE, FALSE, NULL);
    control("geometry", file, 0x70000, 0, 24);
    control("length", file, 0x7405C, 0, 8);
    control("cdrom", file, 0x2404C, 0, 24);
    control("reparse", file, 0x900A8, 0, 1024);
    control("unknown", file, 0x12345678, 0, 0);
    control("event", event, 0x70000, 0, 24);
    control("null", NULL, 0x70000, 0, 24);
    control("console", GetStdHandle(STD_OUTPUT_HANDLE), 0x70000, 0, 24);
    CloseHandle(event);
    CloseHandle(file);
}

void entry(void) {
    HANDLE advapi32 = LoadLibraryA("advapi32.dll");
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    *(void **)&get_security = GetProcAddress(advapi32, "GetFileSecurityW");
    *(void **)&set_security = GetProcAddress(advapi32, "SetFileSecurityW");
    *(void **)&lookup = GetProcAddress(advapi32, "LookupPrivilegeValueW");
    *(void **)&adjust = GetProcAddress(advapi32, "AdjustTokenPrivileges");
    *(void **)&open_token = GetProcAddress(advapi32, "OpenProcessToken");
    security();
    privileges();
    controls();
    DeleteFileA("filesec.tmp");
    ExitProcess(42);
}
