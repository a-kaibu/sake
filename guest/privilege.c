/*
 * 特権の名前と調整の advapi32 (LookupPrivilegeValueW・LookupPrivilegeValueA・AdjustTokenPrivileges) のゲスト。名前ごとの
 * LUID、無い名前、調整の返り値と最後のエラーを書く。調整する特権は、管理者に上げていてもいなくても答えの同じもの
 * (どのトークンにも無い SeLockMemoryPrivilege・SeCreateTokenPrivilege、どのトークンにもある SeChangeNotifyPrivilege)。
 *
 * sake と Windows 実機で標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    DWORD low;
    DWORD high;
} LUID;

typedef struct {
    LUID luid;
    DWORD attributes;
} LUID_AND_ATTRIBUTES;

typedef struct {
    DWORD count;
    LUID_AND_ATTRIBUTES privileges[2];
} TOKEN_PRIVILEGES;

IMPORT BOOL WINAPI LookupPrivilegeValueW(const WCHAR *system, const WCHAR *name, LUID *luid);
IMPORT BOOL WINAPI LookupPrivilegeValueA(LPCSTR system, LPCSTR name, LUID *luid);
IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI AdjustTokenPrivileges(HANDLE token, BOOL disable_all, const TOKEN_PRIVILEGES *wanted, DWORD length,
                                         TOKEN_PRIVILEGES *previous, DWORD *written);

IMPORT HANDLE WINAPI GetCurrentProcess(void);

#define MARK 1234u
#define TOKEN_QUERY 0x8u
#define TOKEN_ADJUST_PRIVILEGES 0x20u
#define ENABLED 2u

static void lookup(const char *name) {
    static WCHAR wide[64];
    LUID luid = {0xCDCDCDCDu, 0xCDCDCDCDu};
    BOOL found;
    DWORD error;
    int i = 0;
    do {
        wide[i] = (WCHAR)(unsigned char)name[i];
    } while (name[i++] != 0);
    SetLastError(MARK);
    found = LookupPrivilegeValueW(NULL, wide, &luid);
    error = GetLastError();
    put(name);
    line(".found", (DWORD)found);
    put(name);
    line(".error", error);
    put(name);
    line(".low", luid.low);
    put(name);
    line(".high", luid.high);
}

static void adjust(const char *name, HANDLE token, DWORD count, DWORD first, DWORD second, DWORD attributes) {
    TOKEN_PRIVILEGES wanted = {0};
    BOOL done;
    DWORD error;
    wanted.count = count;
    wanted.privileges[0].luid.low = first;
    wanted.privileges[0].attributes = attributes;
    wanted.privileges[1].luid.low = second;
    wanted.privileges[1].attributes = attributes;
    SetLastError(MARK);
    done = AdjustTokenPrivileges(token, FALSE, &wanted, 0, NULL, NULL);
    error = GetLastError();
    put(name);
    line(".done", (DWORD)done);
    put(name);
    line(".error", error);
}

void entry(void) {
    static const char *const names[] = {
        "SeCreateTokenPrivilege", "SeAssignPrimaryTokenPrivilege", "SeLockMemoryPrivilege", "SeIncreaseQuotaPrivilege",
        "SeMachineAccountPrivilege", "SeTcbPrivilege", "SeSecurityPrivilege", "SeTakeOwnershipPrivilege",
        "SeLoadDriverPrivilege", "SeSystemProfilePrivilege", "SeSystemtimePrivilege", "SeProfileSingleProcessPrivilege",
        "SeIncreaseBasePriorityPrivilege", "SeCreatePagefilePrivilege", "SeCreatePermanentPrivilege", "SeBackupPrivilege",
        "SeRestorePrivilege", "SeShutdownPrivilege", "SeDebugPrivilege", "SeAuditPrivilege", "SeSystemEnvironmentPrivilege",
        "SeChangeNotifyPrivilege", "SeRemoteShutdownPrivilege", "SeUndockPrivilege", "SeSyncAgentPrivilege",
        "SeEnableDelegationPrivilege", "SeManageVolumePrivilege", "SeImpersonatePrivilege", "SeCreateGlobalPrivilege",
        "SeTrustedCredManAccessPrivilege", "SeRelabelPrivilege", "SeIncreaseWorkingSetPrivilege", "SeTimeZonePrivilege",
        "SeCreateSymbolicLinkPrivilege", "SeDelegateSessionUserImpersonatePrivilege", "selockmemoryprivilege",
        "SeNothingPrivilege", "", "SeLockMemoryPrivilege "};
    HANDLE token = NULL;
    HANDLE query = NULL;
    LUID luid = {0, 0};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof(names) / sizeof(names[0]); i++) {
        lookup(names[i]);
    }
    SetLastError(MARK);
    line("ansi.found", (DWORD)LookupPrivilegeValueA(NULL, "SeRestorePrivilege", &luid));
    line("ansi.low", luid.low);
    OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &token);
    OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &query);
    adjust("lock", token, 1, 4, 0, ENABLED);
    adjust("lock.off", token, 1, 4, 0, 0);
    adjust("create", token, 1, 2, 0, ENABLED);
    adjust("notify", token, 1, 23, 0, ENABLED);
    adjust("mixed", token, 2, 23, 4, ENABLED);
    adjust("none", token, 0, 0, 0, ENABLED);
    adjust("unknown", token, 1, 999, 0, ENABLED);
    adjust("query", query, 1, 23, 0, ENABLED);
    CloseHandle(token);
    CloseHandle(query);
    adjust("closed", token, 1, 23, 0, ENABLED);
    ExitProcess(42);
}
