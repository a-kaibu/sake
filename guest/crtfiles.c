/*
 * ファイルの属性・名前・一覧の縦断シナリオ (msvcrt.dll): _access・_chmod・_unlink・_wunlink・_fullpath・_findfirst・
 * _findnext・_findclose・_stat・_stati64・_fstat。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

IMPORT BOOL WINAPI CreateDirectoryA(const char *name, void *security);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD room, char *out);
IMPORT DWORD WINAPI GetFileAttributesA(const char *name);
#define FILE_ATTRIBUTE_NORMAL 0x80u
IMPORT BOOL WINAPI RemoveDirectoryA(const char *name);
IMPORT BOOL WINAPI SetFileTime(HANDLE file, const unsigned long long *created, const unsigned long long *accessed,
                               const unsigned long long *written);

/* 2001 年 2 月 3 日 4 時 5 分 6 秒から、1 時間おきの三つの時刻 (UTC)。 */
#define CREATED 126256467060000000ull
#define ACCESSED (CREATED + 36000000000ull)
#define WRITTEN (CREATED + 72000000000ull)

static void result(const char *name, int value) {
    put(name);
    line("", (DWORD)value);
    put(name);
    line(".errno", value == -1 ? (DWORD)*_errno() : 0);
}

static void make(const char *name, const char *text) {
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    DWORD written = 0;
    WriteFile(file, text, (DWORD)strlen(text), &written, 0);
    SetFileTime(file, &(unsigned long long){CREATED}, &(unsigned long long){ACCESSED}, &(unsigned long long){WRITTEN});
    CloseHandle(file);
}

static void status(const char *name, int value, const struct _stati64 *s, int times) {
    result(name, value);
    if (value != 0) {
        return;
    }
    put(name);
    line(".mode", s->st_mode);
    put(name);
    line(".nlink", (DWORD)s->st_nlink);
    put(name);
    line(".same_device", (DWORD)(s->st_dev == s->st_rdev));
    put(name);
    line(".ids", (DWORD)(s->st_ino + s->st_uid + s->st_gid));
    put(name);
    line(".size", (DWORD)s->st_size);
    if (times) {
        put(name);
        line(".atime", (DWORD)s->st_atime);
        put(name);
        line(".mtime", (DWORD)s->st_mtime);
        put(name);
        line(".ctime", (DWORD)s->st_ctime);
    }
}

static void listing(const char *pattern) {
    struct _finddata_t entry;
    long find = _findfirst(pattern, &entry);
    result("find.first", find == -1 ? -1 : 0);
    if (find == -1) {
        return;
    }
    do {
        put("find.name=");
        put(entry.name);
        put("\r\n");
        line("find.attrib", entry.attrib);
        if (entry.name[0] != '.') {
            line("find.size", (DWORD)entry.size);
            line("find.write", (DWORD)entry.time_write);
            line("find.create", (DWORD)entry.time_create);
            line("find.access", (DWORD)entry.time_access);
        }
    } while (_findnext(find, &entry) == 0);
    line("find.end.errno", (DWORD)*_errno());
    result("find.close", _findclose(find));
}

static void statuses(void) {
    struct _stati64 wide;
    struct _stat narrow;
    status("stat.file", _stati64("crtfiles.d\\b.txt", &wide), &wide, 1);
    status("stat.exe", _stati64("crtfiles.d\\a.EXE", &wide), &wide, 0);
    status("stat.bat", _stati64("crtfiles.d\\c.bat", &wide), &wide, 0);
    status("stat.directory", _stati64("crtfiles.d", &wide), &wide, 0);
    status("stat.root", _stati64("\\", &wide), &wide, 1);
    status("stat.missing", _stati64("crtfiles.d\\none", &wide), &wide, 0);
    status("stat.wildcard", _stati64("crtfiles.d\\*.txt", &wide), &wide, 0);
    status("stat.empty", _stati64("", &wide), &wide, 0);
    result("stat.narrow", _stat("crtfiles.d\\b.txt", &narrow));
    line("stat.narrow.mode", narrow.st_mode);
    line("stat.narrow.size", (DWORD)narrow.st_size);
    line("stat.narrow.mtime", (DWORD)narrow.st_mtime);
}

static void descriptors(void) {
    struct _stat s;
    FILE *file = fopen("crtfiles.d\\b.txt", "r");
    result("fstat.file", _fstat(_fileno(file), &s));
    line("fstat.file.mode", s.st_mode);
    line("fstat.file.nlink", (DWORD)s.st_nlink);
    line("fstat.file.dev", s.st_dev);
    line("fstat.file.size", (DWORD)s.st_size);
    line("fstat.file.mtime", (DWORD)s.st_mtime);
    line("fstat.file.ctime", (DWORD)s.st_ctime);
    fclose(file);
    result("fstat.input", _fstat(0, &s));
    line("fstat.input.mode", s.st_mode);
    line("fstat.input.nlink", (DWORD)s.st_nlink);
    line("fstat.input.same", (DWORD)(s.st_dev == s.st_rdev && s.st_dev == 0));
    result("fstat.closed", _fstat(77, &s));
}

static int ends_with(const char *text, const char *end) {
    size_t length = strlen(text);
    size_t n = strlen(end);
    return length >= n && strcmp(text + length - n, end) == 0;
}

static void paths(void) {
    char full[261];
    char current[261];
    char *made;
    DWORD length = GetCurrentDirectoryA(sizeof(current), current);
    line("fullpath.given", (DWORD)(_fullpath(full, "crtfiles.d\\..\\x.txt", sizeof(full)) == full));
    line("fullpath.below_current", (DWORD)(length != 0 && strncmp(full, current, strlen(current)) == 0));
    line("fullpath.name", (DWORD)ends_with(full, "\\x.txt"));
    made = _fullpath(NULL, "x.txt", 0);
    line("fullpath.made", (DWORD)(made != NULL && ends_with(made, "\\x.txt")));
    free(made);
    line("fullpath.empty", (DWORD)(_fullpath(full, "", sizeof(full)) != NULL && _stricmp(full, current) == 0));
    line("fullpath.short", (DWORD)(_fullpath(full, "x.txt", 3) == NULL));
    line("fullpath.short.errno", (DWORD)*_errno());
}

void entry(void) {
    static const unsigned short wide_name[] = {'c', 'r', 't', 'f', 'i', 'l', 'e', 's', '.', 'd', '\\', 'c', '.', 'b', 'a', 't', 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA("crtfiles.d", 0);
    make("crtfiles.d\\b.txt", "hello");
    make("crtfiles.d\\a.EXE", "MZ");
    make("crtfiles.d\\c.bat", "");

    listing("crtfiles.d\\*");
    listing("crtfiles.d\\*.txt");
    listing("crtfiles.d\\*.none");
    listing("crtfiles.none\\*");

    result("access.exists", _access("crtfiles.d\\b.txt", 0));
    result("access.write", _access("crtfiles.d\\b.txt", 2));
    result("access.directory", _access("crtfiles.d", 6));
    result("access.missing", _access("crtfiles.d\\none", 0));
    result("access.execute", _access("crtfiles.d\\b.txt", 1));
    result("chmod.read", _chmod("crtfiles.d\\b.txt", 0x100));
    line("chmod.read.attributes", GetFileAttributesA("crtfiles.d\\b.txt"));
    result("access.readonly.read", _access("crtfiles.d\\b.txt", 4));
    result("access.readonly.write", _access("crtfiles.d\\b.txt", 2));
    statuses();
    result("unlink.readonly", _unlink("crtfiles.d\\b.txt"));
    result("chmod.write", _chmod("crtfiles.d\\b.txt", 0x180));
    line("chmod.write.attributes", GetFileAttributesA("crtfiles.d\\b.txt"));
    result("chmod.missing", _chmod("crtfiles.d\\none", 0x180));
    descriptors();
    paths();

    result("unlink.file", _unlink("crtfiles.d\\b.txt"));
    result("unlink.missing", _unlink("crtfiles.d\\b.txt"));
    result("wunlink.file", _wunlink(wide_name));
    result("wunlink.missing", _wunlink(wide_name));
    result("unlink.last", _unlink("crtfiles.d\\a.EXE"));
    RemoveDirectoryA("crtfiles.d");
    exit(42);
}
