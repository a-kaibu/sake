/*
 * x64 のアプリが呼ぶ kernel32・ole32・advapi32・shell32・shlwapi の関数の縦断シナリオ。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、機械や実行で変わる値 (ハンドル、時刻、
 * 道筋、言語) を含めない。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef void *HKEY;
typedef struct {
    DWORD data1;
    unsigned short data2, data3;
    unsigned char data4[8];
} GUID;

IMPORT BOOL WINAPI CopyFileW(const WCHAR *from, const WCHAR *to, BOOL fail_if_exists);
IMPORT int WINAPI lstrcmpW(const WCHAR *a, const WCHAR *b);
IMPORT int WINAPI lstrcmpiA(const char *a, const char *b);
IMPORT char *WINAPI lstrcpynA(char *to, const char *from, int size);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT HANDLE WINAPI CreateMutexW(void *security, BOOL owned, const WCHAR *name);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);
IMPORT void WINAPI RtlGetNtVersionNumbers(DWORD *major, DWORD *minor, DWORD *build);
IMPORT DWORD WINAPI SleepEx(DWORD milliseconds, BOOL alertable);
IMPORT void WINAPI GetLocalTime(SYSTEMTIME *out_time);
IMPORT DWORD WINAPI GetUserDefaultLCID(void);
IMPORT int WINAPI GetLocaleInfoA(DWORD locale, DWORD type, char *data, int size);
IMPORT int WINAPI GetLocaleInfoEx(const WCHAR *locale, DWORD type, WCHAR *data, int size);
IMPORT int WINAPI LCMapStringA(DWORD locale, DWORD flags, const char *from, int from_size, char *to, int to_size);
IMPORT void *WINAPI GlobalAlloc(DWORD flags, SIZE_T size);
IMPORT void *WINAPI GlobalFree(void *block);
IMPORT BOOL WINAPI GlobalUnlock(void *block);
IMPORT DWORD WINAPI GetLongPathNameW(const WCHAR *short_path, WCHAR *long_path, DWORD size);
IMPORT DWORD WINAPI GetFinalPathNameByHandleW(HANDLE file, WCHAR *path, DWORD size, DWORD flags);
IMPORT BOOL WINAPI DeleteFileW(const WCHAR *path);
IMPORT HANDLE WINAPI CreateToolhelp32Snapshot(DWORD flags, DWORD process);
IMPORT void *WINAPI FindResourceW(void *module, const WCHAR *name, const WCHAR *type);
IMPORT BOOL WINAPI CancelIo(HANDLE file);
IMPORT DWORD WINAPI GetConsoleOutputCP(void);
IMPORT BOOL WINAPI TerminateProcess(HANDLE process, DWORD code);
IMPORT long WINAPI CoCreateGuid(GUID *guid);
IMPORT int WINAPI StringFromGUID2(const GUID *guid, WCHAR *text, int size);
IMPORT long WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT long WINAPI OleInitialize(void *reserved);
IMPORT void WINAPI OleUninitialize(void);
IMPORT long WINAPI RegOpenKeyExW(HKEY key, const WCHAR *path, DWORD options, DWORD access, HKEY *result);
IMPORT long WINAPI RegCreateKeyExW(HKEY key, const WCHAR *path, DWORD reserved, WCHAR *class_name, DWORD options, DWORD access, void *security, HKEY *result, DWORD *disposition);
IMPORT long WINAPI RegSetValueExW(HKEY key, const WCHAR *name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT long WINAPI RegQueryValueExA(HKEY key, const char *name, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT long WINAPI RegDeleteValueW(HKEY key, const WCHAR *name);
IMPORT long WINAPI RegDeleteKeyW(HKEY key, const WCHAR *path);
IMPORT long WINAPI RegCloseKey(HKEY key);
IMPORT long WINAPI SHGetFolderPathW(void *owner, int folder, HANDLE token, DWORD flags, WCHAR *path);
IMPORT BOOL WINAPI PathCanonicalizeW(WCHAR *to, const WCHAR *from);

static void put_wide(const char *name, const WCHAR *text) {
    char narrow[128];
    int i = 0;
    while (i < 127 && text[i] != 0) {
        narrow[i] = (char)text[i];
        i++;
    }
    narrow[i] = 0;
    put(name);
    put("=");
    put(narrow);
    put("\r\n");
}

static void strings(void) {
    char narrow[64];
    line("compare", (DWORD)lstrcmpW(u"abc", u"abd"));
    line("ignore case", (DWORD)lstrcmpiA("ABC", "abc"));
    lstrcpynA(narrow, "truncated", 6);
    put("copy=");
    put(narrow);
    put("\r\n");
    line("mapped", (DWORD)LCMapStringA(0x409, 0x200, "abc", -1, narrow, 64));
    put("upper=");
    put(narrow);
    put("\r\n");
    line("info", (DWORD)GetLocaleInfoA(0x409, 0x1001, narrow, 64));
    put("language=");
    put(narrow);
    put("\r\n");
    WCHAR wide[64];
    line("info ex", (DWORD)GetLocaleInfoEx(u"en-US", 0x1001, wide, 64));
    put_wide("language ex", wide);
    line("locale", GetUserDefaultLCID() != 0);
}

static void files(void) {
    WCHAR path[300];
    HANDLE file = CreateFileW(u"x64system.tmp", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0x80, 0);
    line("made", file != INVALID_HANDLE_VALUE);
    line("cancel", (DWORD)CancelIo(file));
    line("final", GetFinalPathNameByHandleW(file, path, 300, 0) != 0);
    CloseHandle(file);
    line("copied", (DWORD)CopyFileW(u"x64system.tmp", u"x64system.copy", 1));
    line("again", (DWORD)CopyFileW(u"x64system.tmp", u"x64system.copy", 1));
    line("error", GetLastError());
    line("long", GetLongPathNameW(u"x64system.tmp", path, 300));
    put_wide("path", path);
    DeleteFileW(u"x64system.tmp");
    DeleteFileW(u"x64system.copy");
}

static void processes(void) {
    HANDLE process = OpenProcess(0x1000, 0, GetCurrentProcessId());
    line("opened", process != 0);
    CloseHandle(process);
    HANDLE mutex = CreateMutexW(0, 1, 0);
    line("released", (DWORD)ReleaseMutex(mutex));
    line("not owned", (DWORD)ReleaseMutex(mutex));
    line("error", GetLastError());
    CloseHandle(mutex);
    line("slept", SleepEx(1, 1));
    static SYSTEMTIME now;
    GetLocalTime(&now);
    line("year", now.month >= 1 && now.month <= 12);
    void *block = GlobalAlloc(0x40, 16);
    line("unlocked", (DWORD)GlobalUnlock(block));
    GlobalFree(block);
    HANDLE snapshot = CreateToolhelp32Snapshot(2, 0);
    line("snapshot", snapshot != INVALID_HANDLE_VALUE);
    CloseHandle(snapshot);
    line("resource", FindResourceW(0, u"none", u"none") != 0);
    line("console", GetConsoleOutputCP() != 0);
}

static void objects(void) {
    static const GUID fixed = {0x12345678, 0x9abc, 0xdef0, {1, 2, 3, 4, 5, 6, 7, 8}};
    GUID made;
    WCHAR text[64];
    line("initialized", (DWORD)CoInitialize(0));
    line("guid", (DWORD)CoCreateGuid(&made));
    line("version", made.data3 >> 12);
    line("length", (DWORD)StringFromGUID2(&fixed, text, 64));
    put_wide("text", text);
    CoUninitialize();
    line("ole", (DWORD)OleInitialize(0));
    OleUninitialize();
}

static void registry(void) {
    HKEY key = 0;
    char data[32];
    DWORD type = 0, size = sizeof(data);
    HKEY user = (HKEY)(SIZE_T)(long)0x80000001u;
    line("key", (DWORD)RegCreateKeyExW(user, u"Software\\sake-x64system", 0, 0, 0, 0xF003F, 0, &key, 0));
    line("set", (DWORD)RegSetValueExW(key, u"sake-x64system", 0, 1, u"value", 12));
    line("query", (DWORD)RegQueryValueExA(key, "sake-x64system", 0, &type, data, &size));
    line("type", type);
    line("size", size);
    put("data=");
    put(data);
    put("\r\n");
    line("delete", (DWORD)RegDeleteValueW(key, u"sake-x64system"));
    line("delete again", (DWORD)RegDeleteValueW(key, u"sake-x64system"));
    RegCloseKey(key);
    line("delete key", (DWORD)RegDeleteKeyW(user, u"Software\\sake-x64system"));
}

static void folders(void) {
    WCHAR path[300];
    line("folder", (DWORD)SHGetFolderPathW(0, 0x1a, 0, 0, path));
    line("drive", path[1] == ':');
    line("canonical", (DWORD)PathCanonicalizeW(path, u"C:\\a\\.\\b\\..\\c"));
    put_wide("result", path);
}

static void versions(void) {
    DWORD major = 0;
    DWORD minor = 0;
    DWORD build = 0;
    RtlGetNtVersionNumbers(&major, &minor, &build);
    line("major", major);
    line("minor", minor);
    line("build_marked", build >> 28);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    strings();
    files();
    processes();
    objects();
    registry();
    folders();
    versions();
    TerminateProcess(GetCurrentProcess(), 42);
    ExitProcess(1);
}
