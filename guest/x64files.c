/*
 * x64 からファイルと時刻の関数を呼ぶ縦断シナリオ: 道筋の W 関数、ディレクトリの一覧、属性、長さと位置、今のディレクトリ、時刻の変換。
 * どれも構造の形は 32 ビットと同じで、幅の違うのは番地・ハンドル・64 ビットの引数だけ。
 *
 * 今のディレクトリや時刻のように実行ごとに変わる値は、互いの関係だけを書く。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned long long QWORD;

typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved[2];
    WCHAR name[260];
    WCHAR short_name[14];
} FIND_DATA;
_Static_assert(sizeof(FIND_DATA) == 592, "WIN32_FIND_DATAW の大きさ");

typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD volume;
    DWORD size_high;
    DWORD size_low;
    DWORD links;
    DWORD index[2];
} FILE_INFORMATION;

typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD size_high;
    DWORD size_low;
} ATTRIBUTE_DATA;

IMPORT HANDLE WINAPI CreateFileW(const WCHAR *name, DWORD access, DWORD share, LPVOID security, DWORD disposition, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI DeleteFileW(const WCHAR *name);
IMPORT BOOL WINAPI CreateDirectoryW(const WCHAR *name, LPVOID security);
IMPORT BOOL WINAPI RemoveDirectoryW(const WCHAR *name);
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);
IMPORT BOOL WINAPI FlushFileBuffers(HANDLE file);
IMPORT DWORD WINAPI GetFileAttributesW(const WCHAR *name);
IMPORT BOOL WINAPI GetFileAttributesExW(const WCHAR *name, DWORD level, LPVOID data);
IMPORT BOOL WINAPI SetFileAttributesW(const WCHAR *name, DWORD attributes);
IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, FILE_INFORMATION *information);
IMPORT HANDLE WINAPI FindFirstFileW(const WCHAR *pattern, FIND_DATA *data);
IMPORT HANDLE WINAPI FindFirstFileExW(const WCHAR *pattern, DWORD level, LPVOID data, DWORD search, LPVOID filter, DWORD flags);
IMPORT BOOL WINAPI FindNextFileW(HANDLE find, FIND_DATA *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);
IMPORT DWORD WINAPI GetFullPathNameW(const WCHAR *name, DWORD size, WCHAR *path, WCHAR **file);
IMPORT DWORD WINAPI GetCurrentDirectoryW(DWORD size, WCHAR *path);
IMPORT BOOL WINAPI SetCurrentDirectoryW(const WCHAR *path);
IMPORT DWORD WINAPI GetModuleFileNameW(HANDLE module, WCHAR *path, DWORD size);
IMPORT DWORD WINAPI GetTempPathW(DWORD size, WCHAR *path);
IMPORT BOOL WINAPI MoveFileW(const WCHAR *from, const WCHAR *to);
IMPORT BOOL WINAPI MoveFileExW(const WCHAR *from, const WCHAR *to, DWORD flags);
IMPORT BOOL WINAPI MoveFileWithProgressW(const WCHAR *from, const WCHAR *to, void (*progress)(void), void *data, DWORD flags);
IMPORT BOOL WINAPI AreFileApisANSI(void);
IMPORT void WINAPI GetSystemTime(SYSTEMTIME *time);
IMPORT BOOL WINAPI SystemTimeToFileTime(const SYSTEMTIME *time, QWORD *out);
IMPORT LONG WINAPI CompareFileTime(const QWORD *a, const QWORD *b);

#define MARK 0x1234u
#define TOP L"x64files.dir"

static void line_wide(const char *name, QWORD value) {
    put(name);
    put("=");
    put_hex((DWORD)(value >> 32));
    put(" ");
    put_hex((DWORD)value);
    put("\r\n");
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

/* ASCII の範囲の名前を書く。 */
static void name_line(const char *name, const WCHAR *text) {
    char bytes[2] = {0, 0};
    put(name);
    put("=");
    for (; *text != 0; text++) {
        bytes[0] = (char)*text;
        put(bytes);
    }
    put("\r\n");
}

static DWORD wide_length(const WCHAR *text) {
    DWORD n = 0;
    while (text[n] != 0) {
        n++;
    }
    return n;
}

/* `text` が `tail` で終わるか。 */
static DWORD ends(const WCHAR *text, const WCHAR *tail) {
    DWORD whole = wide_length(text);
    DWORD len = wide_length(tail);
    DWORD i;
    if (whole < len) {
        return 0;
    }
    for (i = 0; i < len; i++) {
        if (text[whole - len + i] != tail[i]) {
            return 0;
        }
    }
    return 1;
}

static void make(const WCHAR *name, const char *text) {
    DWORD done = 0;
    HANDLE file = CreateFileW(name, GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
    WriteFile(file, text, length(text), &done, NULL);
    CloseHandle(file);
}

static void contents(void) {
    FILE_INFORMATION information;
    HANDLE file = CreateFileW(L"a.txt", GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
    LONGLONG size = -1;
    LONG high = 0;
    DWORD top = 7;
    result("file.open", file != INVALID_HANDLE_VALUE);
    result("file.size", GetFileSize(file, &top) << 8 | top);
    result("file.size.ex", (DWORD)GetFileSizeEx(file, &size));
    line_wide("file.size.wide", (QWORD)size);
    result("file.seek", SetFilePointer(file, 2, &high, 0) << 8 | (DWORD)high);
    result("file.end", (DWORD)SetEndOfFile(file));
    result("file.shorter", GetFileSize(file, NULL));
    result("file.flush", (DWORD)FlushFileBuffers(file));
    result("file.information", (DWORD)GetFileInformationByHandle(file, &information));
    line("file.information.size", information.size_high << 16 | information.size_low);
    line("file.information.links", information.links);
    line("file.information.archive", information.attributes & 0x20u);
    CloseHandle(file);
    result("file.missing", CreateFileW(L"none.txt", GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL) == INVALID_HANDLE_VALUE);
}

static void listing(void) {
    FIND_DATA data;
    HANDLE find = FindFirstFileW(L"*.txt", &data);
    result("find.first", find != INVALID_HANDLE_VALUE);
    name_line("find.name", data.name);
    line("find.size", data.size_high << 16 | data.size_low);
    result("find.next", (DWORD)FindNextFileW(find, &data));
    name_line("find.name", data.name);
    result("find.last", (DWORD)FindNextFileW(find, &data));
    result("find.close", (DWORD)FindClose(find));
    find = FindFirstFileExW(L"s*", 1, &data, 0, NULL, 0);
    result("find.ex", find != INVALID_HANDLE_VALUE);
    name_line("find.ex.name", data.name);
    line("find.ex.directory", data.attributes & 0x10u);
    result("find.ex.close", (DWORD)FindClose(find));
    line_wide("find.none", (QWORD)FindFirstFileW(L"*.none", &data));
    result("find.none.error", 0);
}

/* 呼ばれたら書く進み具合の関数。 */
static void progressed(void) {
    put("progress called\r\n");
}

static void attributes(void) {
    ATTRIBUTE_DATA data;
    result("attributes.directory", GetFileAttributesW(L"sub") & 0x10u);
    result("attributes.missing", GetFileAttributesW(L"none.txt"));
    result("attributes.set", (DWORD)SetFileAttributesW(L"b.txt", 1));
    result("attributes.read_only", GetFileAttributesW(L"b.txt"));
    result("attributes.delete", (DWORD)DeleteFileW(L"b.txt"));
    result("attributes.clear", (DWORD)SetFileAttributesW(L"b.txt", 0x80u));
    result("attributes.ex", (DWORD)GetFileAttributesExW(L"b.txt", 0, &data));
    line("attributes.ex.size", data.size_high << 16 | data.size_low);
    result("move", (DWORD)MoveFileW(L"b.txt", L"sub\\c.txt"));
    result("move.missing", (DWORD)MoveFileW(L"b.txt", L"d.txt"));
    result("move.taken", (DWORD)MoveFileExW(L"a.txt", L"sub\\c.txt", 0));
    result("move.replace", (DWORD)MoveFileExW(L"a.txt", L"sub\\c.txt", 1));
    /* 進み具合の関数は、同じボリュームの中では呼ばれない (7-Zip の更新が渡す)。 */
    result("move.progress", (DWORD)MoveFileWithProgressW(L"sub\\c.txt", L"c.txt", progressed, NULL, 3));
    result("move.progress.back", (DWORD)MoveFileWithProgressW(L"c.txt", L"sub\\c.txt", NULL, NULL, 3));
}

static void paths(void) {
    static WCHAR current[600];
    static WCHAR path[600];
    WCHAR *file = NULL;
    DWORD len = GetCurrentDirectoryW(600, current);
    line("current.length", len == wide_length(current));
    line("current.top", ends(current, L"\\" TOP));
    line("current.needed", GetCurrentDirectoryW(2, path) == len + 1);
    len = GetFullPathNameW(L"sub\\..\\sub\\c.txt", 600, path, &file);
    line("full.length", len == wide_length(path));
    line("full.path", ends(path, L"\\" TOP L"\\sub\\c.txt"));
    line("full.file", file == path + len - 5);
    file = path;
    GetFullPathNameW(L"sub\\", 600, path, &file);
    line("full.directory", file == NULL);
    line("full.needed", GetFullPathNameW(L"sub", 1, path, NULL) == wide_length(current) + 5);
    len = GetModuleFileNameW(NULL, path, 600);
    line("module.length", len == wide_length(path));
    line("module.name", ends(path, L"\\x64files.exe"));
    result("module.short", GetModuleFileNameW(NULL, path, 3));
    len = GetTempPathW(600, path);
    line("temp", len > 0 && len == wide_length(path) && path[len - 1] == '\\');
    line("ansi", (DWORD)AreFileApisANSI());
}

static void times(void) {
    SYSTEMTIME day = {2024, 2, 0, 29, 23, 59, 58, 123};
    SYSTEMTIME back = {0};
    SYSTEMTIME bad = {2023, 2, 0, 29, 0, 0, 0, 0};
    SYSTEMTIME now;
    QWORD time = 0;
    QWORD later = 0;
    QWORD system = 0;
    result("time.from", (DWORD)SystemTimeToFileTime(&day, &time));
    line_wide("time.value", time);
    result("time.to", (DWORD)FileTimeToSystemTime(&time, &back));
    line("time.date", (DWORD)back.year << 16 | (DWORD)back.month << 8 | back.day);
    line("time.weekday", back.weekday);
    line("time.clock", (DWORD)back.hour << 24 | (DWORD)back.minute << 16 | (DWORD)back.second << 8 | back.milliseconds);
    result("time.bad", (DWORD)SystemTimeToFileTime(&bad, &time));
    GetSystemTimeAsFileTime(&time);
    GetSystemTime(&now);
    GetSystemTimeAsFileTime(&later);
    SystemTimeToFileTime(&now, &system);
    /* GetSystemTime はミリ秒まで。 */
    line("time.now", system + 10000 > time && system <= later);
    line_wide("time.compare", (QWORD)(LONGLONG)CompareFileTime(&time, &time));
    time = later + 1;
    line("time.compare.less", (DWORD)CompareFileTime(&later, &time));
    line("time.compare.more", (DWORD)CompareFileTime(&time, &later));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    result("directory", (DWORD)CreateDirectoryW(TOP, NULL));
    result("directory.again", (DWORD)CreateDirectoryW(TOP, NULL));
    result("directory.enter", (DWORD)SetCurrentDirectoryW(TOP));
    CreateDirectoryW(L"sub", NULL);
    make(L"a.txt", "first");
    make(L"b.txt", "second");
    SetLastError(MARK);
    contents();
    listing();
    attributes();
    paths();
    times();
    result("delete", (DWORD)DeleteFileW(L"sub\\c.txt"));
    result("remove", (DWORD)RemoveDirectoryW(L"sub"));
    result("leave", (DWORD)SetCurrentDirectoryW(L".."));
    result("remove.top", (DWORD)RemoveDirectoryW(TOP));
    result("remove.again", (DWORD)RemoveDirectoryW(TOP));
    put("x64files: done\r\n");
    ExitProcess(42);
}
