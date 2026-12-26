/*
 * 7z.exe の x64 版が呼ぶ Windows の関数のうち、ほかの x64 のゲストが呼ばないものを出力する。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned long long QWORD;

typedef struct {
    DWORD dwLowDateTime, dwHighDateTime;
} FILETIME;

typedef struct {
    DWORD low;
    LONG high;
} LUID;

typedef struct {
    DWORD count;
    LUID luid;
    DWORD attributes;
} Privileges;

typedef struct {
    DWORD length, load;
    QWORD total, available, page_total, page_available, virtual_total, virtual_available, extended;
} MemoryStatus;

/* x64 の VARIANT (24 バイト)。 */
typedef struct {
    unsigned short type, reserved[3];
    WCHAR *text;
    void *record;
} Variant;

IMPORT LONG WINAPI RegOpenKeyExW(HANDLE key, const WCHAR *name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegQueryValueExW(HANDLE key, const WCHAR *name, DWORD *reserved, DWORD *type, unsigned char *data, DWORD *size);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT QWORD WINAPI GetTickCount64(void);
IMPORT BOOL WINAPI PathMatchSpecW(const WCHAR *name, const WCHAR *spec);
IMPORT unsigned char WINAPI SystemFunction036(void *buffer, DWORD length);
IMPORT HANDLE WINAPI CreateSemaphoreW(void *security, LONG initial, LONG maximum, const WCHAR *name);
IMPORT BOOL WINAPI ReleaseSemaphore(HANDLE semaphore, LONG count, LONG *previous);
IMPORT BOOL WINAPI DosDateTimeToFileTime(unsigned short date, unsigned short time, FILETIME *file);
IMPORT BOOL WINAPI FileTimeToDosDateTime(const FILETIME *file, unsigned short *date, unsigned short *time);
IMPORT BOOL WINAPI LocalFileTimeToFileTime(const FILETIME *local, FILETIME *file);
IMPORT BOOL WINAPI SetFileTime(HANDLE file, const FILETIME *created, const FILETIME *accessed, const FILETIME *written);
IMPORT BOOL WINAPI GetDiskFreeSpaceW(const WCHAR *root, DWORD *sectors, DWORD *bytes, DWORD *free_clusters, DWORD *clusters);
IMPORT BOOL WINAPI GetDiskFreeSpaceExW(const WCHAR *directory, QWORD *available, QWORD *total, QWORD *free_bytes);
IMPORT DWORD WINAPI GetLogicalDriveStringsW(DWORD room, WCHAR *buffer);
IMPORT BOOL WINAPI SetDefaultDllDirectories(DWORD flags);
IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI LookupPrivilegeValueA(const char *system, const char *name, LUID *luid);
IMPORT BOOL WINAPI LookupPrivilegeValueW(const WCHAR *system, const WCHAR *name, LUID *luid);
IMPORT BOOL WINAPI AdjustTokenPrivileges(HANDLE token, BOOL disable, const Privileges *state, DWORD size, Privileges *previous, DWORD *needed);
IMPORT int WINAPI MultiByteToWideChar(DWORD page, DWORD flags, const char *from, int count, WCHAR *to, int size);
IMPORT int WINAPI WideCharToMultiByte(DWORD page, DWORD flags, const WCHAR *from, int count, char *to, int size, const char *fill, BOOL *used);
IMPORT DWORD WINAPI GetOEMCP(void);
IMPORT DWORD WINAPI GetVersion(void);
IMPORT BOOL WINAPI GetProcessAffinityMask(HANDLE process, QWORD *process_mask, QWORD *system_mask);
IMPORT BOOL WINAPI SetProcessAffinityMask(HANDLE process, QWORD mask);
IMPORT QWORD WINAPI SetThreadAffinityMask(HANDLE thread, QWORD mask);
IMPORT BOOL WINAPI GetProcessTimes(HANDLE process, FILETIME *created, FILETIME *exited, FILETIME *kernel, FILETIME *user);
IMPORT BOOL WINAPI GlobalMemoryStatusEx(MemoryStatus *status);
IMPORT HANDLE WINAPI OpenEventW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT HANDLE WINAPI OpenFileMappingW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT void WINAPI SetFileApisToOEM(void);
IMPORT WCHAR *WINAPI SysAllocString(const WCHAR *text);
IMPORT WCHAR *WINAPI SysAllocStringLen(const WCHAR *text, DWORD length);
IMPORT WCHAR *WINAPI SysAllocStringByteLen(const char *text, DWORD length);
IMPORT DWORD WINAPI SysStringLen(const WCHAR *text);
IMPORT DWORD WINAPI SysStringByteLen(const WCHAR *text);
IMPORT void WINAPI SysFreeString(WCHAR *text);
IMPORT LONG WINAPI VariantClear(Variant *variant);
IMPORT LONG WINAPI VariantCopy(Variant *to, const Variant *from);
IMPORT WCHAR *WINAPI CharUpperW(WCHAR *text);
IMPORT char *WINAPI CharPrevExA(unsigned short page, const char *start, const char *current, DWORD flags);

#define CURRENT_PROCESS ((HANDLE)-1)
#define CURRENT_THREAD ((HANDLE)-2)
#define CURRENT_USER ((HANDLE)(LONGLONG)(LONG)0x80000001)

static void adjust(const char *name, HANDLE token, const Privileges *wanted) {
    SetLastError(1234);
    line(name, AdjustTokenPrivileges(token, 0, wanted, 0, NULL, NULL) != 0);
    line("adjusted", GetLastError());
}

/* 特権の番号と、上げていなくても上げていても同じになる有効化 (全ての利用者が持つ特権と、誰も持たない特権)。 */
static void privileges(void) {
    static const char *const names[] = {
        "SeCreateTokenPrivilege",
        "SeAssignPrimaryTokenPrivilege",
        "SeLockMemoryPrivilege",
        "SeIncreaseQuotaPrivilege",
        "SeMachineAccountPrivilege",
        "SeTcbPrivilege",
        "SeSecurityPrivilege",
        "SeTakeOwnershipPrivilege",
        "SeLoadDriverPrivilege",
        "SeSystemProfilePrivilege",
        "SeSystemtimePrivilege",
        "SeProfileSingleProcessPrivilege",
        "SeIncreaseBasePriorityPrivilege",
        "SeCreatePagefilePrivilege",
        "SeCreatePermanentPrivilege",
        "SeBackupPrivilege",
        "SeRestorePrivilege",
        "SeShutdownPrivilege",
        "SeDebugPrivilege",
        "SeAuditPrivilege",
        "SeSystemEnvironmentPrivilege",
        "SeChangeNotifyPrivilege",
        "SeRemoteShutdownPrivilege",
        "SeUndockPrivilege",
        "SeSyncAgentPrivilege",
        "SeEnableDelegationPrivilege",
        "SeManageVolumePrivilege",
        "SeImpersonatePrivilege",
        "SeCreateGlobalPrivilege",
        "SeTrustedCredManAccessPrivilege",
        "SeRelabelPrivilege",
        "SeIncreaseWorkingSetPrivilege",
        "SeTimeZonePrivilege",
        "SeCreateSymbolicLinkPrivilege",
        "SeDelegateSessionUserImpersonatePrivilege"};
    HANDLE token = NULL, query = NULL;
    Privileges wanted = {1, {0, 0}, 2};
    LUID luid;
    int i;
    for (i = 0; i < 35; i++) {
        luid.low = 0;
        luid.high = 9;
        line("lookup", LookupPrivilegeValueA(NULL, names[i], &luid) != 0);
        line("luid", luid.low + (DWORD)luid.high);
    }
    SetLastError(1234);
    line("unknown", LookupPrivilegeValueW(NULL, (const WCHAR *)L"SeNothingPrivilege", &luid) != 0);
    line("unknownerror", GetLastError());
    line("token", OpenProcessToken(CURRENT_PROCESS, 0x28, &token) != 0);
    line("notify", LookupPrivilegeValueW(NULL, (const WCHAR *)L"sechangenotifyprivilege", &wanted.luid) != 0);
    adjust("held", token, &wanted);
    wanted.luid.low = 2;
    adjust("notheld", token, &wanted);
    line("readonly", OpenProcessToken(CURRENT_PROCESS, 8, &query) != 0);
    adjust("denied", query, &wanted);
    CloseHandle(query);
    CloseHandle(token);
}

static void registry(void) {
    HANDLE key = NULL;
    DWORD size = 0;
    line("open", RegOpenKeyExW(CURRENT_USER, (const WCHAR *)L"Software", 0, 0x20019, &key));
    line("opened", key != NULL);
    /* ほかのプログラムの書く値は機械で変わるので、開いていないハンドルで呼ぶ。 */
    line("query", RegQueryValueExW(NULL, (const WCHAR *)L"sake-x64shell-missing", NULL, NULL, NULL, &size));
    line("close", RegCloseKey(key));
}

static void times(HANDLE file) {
    FILETIME local, utc, again, created, exited, kernel, user;
    unsigned short date = 0, time = 0;
    line("fromdos", DosDateTimeToFileTime(0x5A21, 0x6000, &local) != 0);
    line("high", local.dwHighDateTime);
    line("low", local.dwLowDateTime);
    line("todos", FileTimeToDosDateTime(&local, &date, &time) != 0);
    line("date", date);
    line("time", time);
    line("toutc", LocalFileTimeToFileTime(&local, &utc) != 0);
    line("tolocal", FileTimeToLocalFileTime((const unsigned long long *)&utc, (unsigned long long *)&again) != 0);
    line("same", again.dwLowDateTime == local.dwLowDateTime && again.dwHighDateTime == local.dwHighDateTime);
    line("settime", SetFileTime(file, NULL, NULL, &utc) != 0);
    line("processtimes", GetProcessTimes(CURRENT_PROCESS, &created, &exited, &kernel, &user) != 0);
    line("started", created.dwHighDateTime != 0);
}

static void machine(void) {
    DWORD sectors = 0, bytes = 0, free_clusters = 0, clusters = 0;
    QWORD available = 0, total = 0, free_bytes = 0, process_mask = 0, system_mask = 0;
    static WCHAR drives[256];
    static MemoryStatus memory;
    line("oemcp", GetOEMCP());
    line("version", GetVersion() & 0xFFFF);
    line("space", GetDiskFreeSpaceW((const WCHAR *)L"C:\\", &sectors, &bytes, &free_clusters, &clusters) != 0);
    line("sector", bytes >= 512);
    line("spaceex", GetDiskFreeSpaceExW((const WCHAR *)L"C:\\", &available, &total, &free_bytes) != 0);
    line("total", total >= available && available > 0);
    line("drives", GetLogicalDriveStringsW(256, drives) > 0);
    line("first", drives[0] == 'C' && drives[1] == ':' && drives[2] == '\\');
    line("affinity", GetProcessAffinityMask(CURRENT_PROCESS, &process_mask, &system_mask) != 0);
    line("masks", process_mask != 0 && (process_mask & system_mask) == process_mask);
    line("setaffinity", SetProcessAffinityMask(CURRENT_PROCESS, process_mask) != 0);
    line("threadaffinity", SetThreadAffinityMask(CURRENT_THREAD, process_mask) == process_mask);
    memory.length = sizeof memory;
    line("memory", GlobalMemoryStatusEx(&memory) != 0);
    line("physical", memory.total > 0 && memory.available <= memory.total);
    SetFileApisToOEM();
}

static void objects(void) {
    LONG previous = -1;
    HANDLE semaphore = CreateSemaphoreW(NULL, 0, 4, NULL);
    line("semaphore", semaphore != NULL);
    line("release", ReleaseSemaphore(semaphore, 2, &previous) != 0);
    line("previous", (DWORD)previous);
    CloseHandle(semaphore);
    line("event", OpenEventW(2, 0, (const WCHAR *)L"sake-x64shell-none") != NULL);
    line("eventerror", GetLastError());
    line("mapping", OpenFileMappingW(4, 0, (const WCHAR *)L"sake-x64shell-none") != NULL);
    line("mappingerror", GetLastError());
}

static void strings(void) {
    WCHAR *text = SysAllocString((const WCHAR *)L"abcdef");
    WCHAR *part = SysAllocStringLen((const WCHAR *)L"abcdef", 3);
    WCHAR *bytes = SysAllocStringByteLen("abcde", 5);
    static WCHAR upper[] = {'a', 'b', 'c', 0};
    const char *word = "xyz";
    Variant from = {8, {0, 0, 0}, NULL, NULL}, to = {0, {0, 0, 0}, NULL, NULL};
    line("length", SysStringLen(text));
    line("part", SysStringLen(part));
    line("bytes", SysStringByteLen(bytes));
    from.text = text;
    line("copy", (DWORD)VariantCopy(&to, &from));
    line("copied", to.type == 8 && to.text != text && SysStringLen(to.text) == 6 && to.text[5] == 'f');
    line("clear", (DWORD)VariantClear(&to));
    line("cleared", to.type);
    SysFreeString(text);
    SysFreeString(part);
    SysFreeString(bytes);
    line("upper", CharUpperW(upper) == upper && upper[0] == 'A' && upper[2] == 'C');
    line("previous", (DWORD)(CharPrevExA(1252, word, word + 2, 0) - word));
}

/* 名前だけの読み込みで探す所を狭める (7z.exe の起動の初め)。 */
static void directories(void) {
    static const DWORD flags[] = {0, 0x100, 0x2000, 0x800, 0x400, 0x200, 0x1000};
    int i;
    for (i = 0; i < 7; i++) {
        SetLastError(1234);
        line("directories", SetDefaultDllDirectories(flags[i]) != 0);
        line("directorieserror", GetLastError());
    }
    line("system", LoadLibraryA("kernel32.dll") != NULL);
}

/* OEM のコードページ (7z.exe がコンソールへ書くとき) の変換。 */
static void oem(void) {
    static WCHAR wide[256];
    static unsigned char bytes[256], back[256];
    int i, count, same = 1;
    BOOL used = 9;
    for (i = 0; i < 256; i++) bytes[i] = (unsigned char)i;
    line("oemwide", (DWORD)MultiByteToWideChar(1, 0, (const char *)bytes, 256, wide, 256));
    for (i = 0; i < 256; i += 16) line("oemunit", (DWORD)wide[i] << 16 | wide[i + 15]);
    count = WideCharToMultiByte(1, 0, wide, 256, (char *)back, 256, NULL, &used);
    for (i = 0; i < 256; i++) same &= back[i] == bytes[i];
    line("oemback", (DWORD)count);
    line("oemsame", (DWORD)same);
    line("oemused", (DWORD)used);
    SetLastError(1234);
    line("oemshort", (DWORD)WideCharToMultiByte(437, 0, wide, 256, (char *)back, 10, NULL, NULL));
    line("oemshorterror", GetLastError());
}

/* 提供者の要らない乱数 (RtlGenRandom)。値は毎回違うので、返り値と、二度が違うことだけを出す。 */
static void randoms(void) {
    static DWORD first[4], second[4];
    int i, same = 1;
    SetLastError(1234);
    line("random", SystemFunction036(first, sizeof first));
    line("randomagain", SystemFunction036(second, sizeof second));
    for (i = 0; i < 4; i++) same &= first[i] == second[i];
    line("randomsame", (DWORD)same);
    line("randomempty", SystemFunction036(NULL, 0));
    line("randomerror", GetLastError());
    /* GetTickCount は GetTickCount64 の下の 32 ビット。 */
    line("tick", (DWORD)GetTickCount64() - GetTickCount() < 1000);
}

/* 名前とパターンの照合。 */
static void specs(void) {
    static const WCHAR *const pairs[][2] = {
        {L"a.txt", L"*.txt"}, {L"a.TXT", L"*.txt"}, {L"a.doc", L"*.txt"}, {L"a.doc", L"*.txt;*.doc"}, {L"a.doc", L"*.txt; *.doc"},
        {L"a.doc", L"*.txt;*.doc "}, {L" a.doc", L"*.doc"}, {L"a.doc", L" *.doc"}, {L"ab.c", L"?.c"}, {L"ab.c", L"??.c"},
        {L"noext", L"*.*"}, {L"noext", L"*."}, {L"noext", L"noext.*"}, {L"a.b", L"*."}, {L"", L"*"},
        {L"", L""}, {L"a", L""}, {L"a", L";*"}, {L"C:\\dir\\a.txt", L"*.txt"}, {L"C:\\dir\\a.txt", L"a.txt"},
        {L"xaybz", L"*a*b*"}, {L"\x00e9.txt", L"\x00c9.TXT"}, {L"\x3042.txt", L"\x3042.*"}, {L"a;b", L"a;b"}, {L"noext", L"*.* "},
        {L"a", L" "}, {L"a", L";"}, {L"a", L"*.txt;"}, {L"a", L"*.txt;;*.doc"},
    };
    DWORD i;
    for (i = 0; i < sizeof(pairs) / sizeof(pairs[0]); i++) {
        line("match", (DWORD)PathMatchSpecW(pairs[i][0], pairs[i][1]));
    }
}

void entry(void) {
    HANDLE file;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    file = CreateFileA("x64shell.tmp", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    privileges();
    registry();
    times(file);
    machine();
    objects();
    strings();
    directories();
    oem();
    randoms();
    specs();
    CloseHandle(file);
    ExitProcess(42);
}
