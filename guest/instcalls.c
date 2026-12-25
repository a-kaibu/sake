/*
 * インストーラがファイルを写す前後に呼ぶ、窓の要らない関数の縦断シナリオ。体験版 c02c の Inno Setup は、再起動を待つファイルの置き換えの有無を
 * レジストリに尋ね、作るフォルダーの親を根まで GetFullPathNameA でたどり、写す先が守られたシステムのファイルかを sfc.dll に尋ね、写したファイルの
 * 書いた時刻を SetFileTime で元の時刻にする。
 *
 * - pending.*: HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Control\Session Manager と、無い値の答え。
 * - root.*: 根になる名前の GetFullPathNameA の答え・名前・名前の部分・最後のエラー。
 * - sfc.*: SfcIsFileProtected の答えと最後のエラー。
 * - time.*: SetFileTime の答え・最後のエラーと、読み直した三つの時刻 (決めた時刻か、前と同じか)。
 *
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned long LSTATUS;
typedef HANDLE HKEY;
typedef unsigned short WCHAR;
typedef struct {
    DWORD low;
    DWORD high;
} STAMP;
typedef BOOL(WINAPI *PROTECTED)(HANDLE rpc, const WCHAR *path);
typedef struct {
    DWORD attributes;
    STAMP created;
    STAMP accessed;
    STAMP written;
    DWORD rest[4];
    char name[260];
    char alternate[16];
} FOUND;

IMPORT LSTATUS WINAPI RegOpenKeyExA(HKEY key, LPCSTR name, DWORD options, DWORD access, HKEY *result);
IMPORT LSTATUS WINAPI RegQueryValueExA(HKEY key, LPCSTR name, DWORD *reserved, DWORD *kind, void *data, DWORD *size);
IMPORT LSTATUS WINAPI RegCloseKey(HKEY key);
IMPORT DWORD WINAPI GetFullPathNameA(LPCSTR name, DWORD size, char *buffer, char **file_part);
IMPORT BOOL WINAPI SetFileTime(HANDLE file, const STAMP *created, const STAMP *accessed, const STAMP *written);
IMPORT BOOL WINAPI GetFileTime(HANDLE file, STAMP *created, STAMP *accessed, STAMP *written);
IMPORT HANDLE WINAPI FindFirstFileA(LPCSTR name, FOUND *found);
IMPORT BOOL WINAPI FindClose(HANDLE find);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT DWORD WINAPI GetModuleFileNameW(HANDLE module, WCHAR *name, DWORD size);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define MARK 1234u
#define HKLM ((HKEY)(unsigned int)0x80000002u)
#define KEY_QUERY_VALUE 1u
#define NAME "instcalls.tmp"

static void put_error(void) {
    DWORD error = GetLastError();
    put(" error=");
    put_hex(error);
}

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    SetLastError(error);
    put_error();
    put("\r\n");
}

static void pending(void) {
    HKEY key = NULL;
    DWORD size = 0;
    LSTATUS status;
    SetLastError(MARK);
    status = RegOpenKeyExA(HKLM, "SYSTEM\\CurrentControlSet\\Control\\Session Manager", 0, KEY_QUERY_VALUE, &key);
    answer("pending.open", status);
    /* PendingFileRenameOperations は、再起動を待つファイルのある機械にだけ在る。 */
    SetLastError(MARK);
    status = RegQueryValueExA(key, "PendingFileRenameOperations2", NULL, NULL, NULL, &size);
    answer("pending.second", status);
    line("pending.size", size);
    SetLastError(MARK);
    answer("pending.close", RegCloseKey(key));
}

static void full(const char *name, DWORD size) {
    char buffer[64] = "untouched";
    char *part = (char *)1;
    DWORD got;
    DWORD error;
    SetLastError(MARK);
    got = GetFullPathNameA(name, size, buffer, &part);
    error = GetLastError();
    put("root.");
    put(name);
    put(" size=");
    put_hex(size);
    put(" got=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put(" text=");
    put(buffer);
    put(" part=");
    put(part == NULL ? "null" : part == (char *)1 ? "untouched" : "set");
    put("\r\n");
}

static void protects(PROTECTED call, const char *name, const WCHAR *path) {
    BOOL answer_value;
    SetLastError(MARK);
    answer_value = call(NULL, path);
    answer(name, (DWORD)answer_value);
}

static int same(const STAMP *a, const STAMP *b) {
    return a->low == b->low && a->high == b->high;
}

static STAMP before[3];

/* 三つの時刻を読み、決めた時刻 `want` か、前に読んだ時刻のままかを書く。 */
static void times(const char *name, HANDLE file, const STAMP *want) {
    STAMP now[3];
    BOOL got;
    int i;
    SetLastError(MARK);
    got = GetFileTime(file, &now[0], &now[1], &now[2]);
    put(name);
    put("=");
    put_hex((DWORD)got);
    put_error();
    for (i = 0; i < 3; i++) {
        put(same(&now[i], want) ? " wanted" : same(&now[i], &before[i]) ? " kept" : " other");
        before[i] = now[i];
    }
    put("\r\n");
}

static void set(const char *name, HANDLE file, const STAMP *created, const STAMP *accessed, const STAMP *written) {
    BOOL done;
    SetLastError(MARK);
    done = SetFileTime(file, created, accessed, written);
    answer(name, (DWORD)done);
}

static void file_times(void) {
    static const STAMP FIRST = {0x12345680u, 0x01C8F0A0u};
    static const STAMP SECOND = {0x89ABCDE0u, 0x01B00000u};
    static const STAMP ZERO = {0, 0};
    static const STAMP KEEP = {0xFFFFFFFFu, 0xFFFFFFFFu};
    FOUND found;
    HANDLE find;
    DWORD count;
    HANDLE file = CreateFileA(NAME, 0xC0000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, "body", 4, &count, NULL);
    GetFileTime(file, &before[0], &before[1], &before[2]);
    set("time.write", file, NULL, NULL, &FIRST);
    times("time.write.read", file, &FIRST);
    set("time.none", file, NULL, NULL, NULL);
    times("time.none.read", file, &FIRST);
    set("time.zero", file, &ZERO, &ZERO, &ZERO);
    times("time.zero.read", file, &FIRST);
    set("time.all", file, &SECOND, &SECOND, &SECOND);
    times("time.all.read", file, &SECOND);
    set("time.keep", file, NULL, NULL, &KEEP);
    times("time.keep.read", file, &SECOND);
    set("time.last", file, NULL, NULL, &FIRST);
    CloseHandle(file);
    find = FindFirstFileA(NAME, &found);
    line("time.found.created", same(&found.created, &SECOND));
    line("time.found.written", same(&found.written, &FIRST));
    FindClose(find);
    file = CreateFileA(NAME, 0x80000000u, 0, NULL, 3, 0x80, NULL);
    set("time.read_only", file, NULL, NULL, &SECOND);
    CloseHandle(file);
    file = CreateFileA(NAME, 0x40000000u, 0, NULL, 3, 0x80, NULL);
    set("time.write_only", file, NULL, NULL, &SECOND);
    SetLastError(MARK);
    answer("time.write_only.read", (DWORD)GetFileTime(file, NULL, NULL, &found.written));
    CloseHandle(file);
    file = CreateFileA(NAME, 0x80000000u, 0, NULL, 3, 0x80, NULL);
    GetFileTime(file, NULL, NULL, &found.written);
    line("time.reopened", same(&found.written, &SECOND));
    CloseHandle(file);
    set("time.no_file", NULL, NULL, NULL, &FIRST);
    DeleteFileA(NAME);
}

void entry(void) {
    HANDLE sfc;
    PROTECTED call;
    static WCHAR exe[260];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("instcalls: start\r\n");
    pending();
    full("C:\\", 64);
    full("c:\\", 64);
    full("C:/", 64);
    full("\\", 64);
    full("C:\\Windows\\..", 64);
    full("C:\\Windows\\..\\", 64);
    full("C:\\", 4);
    full("C:\\", 3);
    SetLastError(MARK);
    sfc = LoadLibraryA("sfc.dll");
    answer("sfc.load", sfc != NULL);
    call = (PROTECTED)GetProcAddress(sfc, "SfcIsFileProtected");
    line("sfc.found", call != NULL);
    protects(call, "sfc.absent", L"C:\\Program Files (x86)\\SakeNoSuchFolder\\unins000.exe");
    protects(call, "sfc.program_folder", L"C:\\Program Files (x86)");
    protects(call, "sfc.system", L"C:\\Windows\\System32\\kernel32.dll");
    protects(call, "sfc.system_absent", L"C:\\Windows\\System32\\sakenosuch.dll");
    protects(call, "sfc.relative", L"unins000.exe");
    GetModuleFileNameW(NULL, exe, 260);
    protects(call, "sfc.file", exe);
    file_times();
    put("instcalls: exit\r\n");
    ExitProcess(42);
}
