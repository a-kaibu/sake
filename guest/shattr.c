/*
 * shell32 の SHGetFileInfoA の SHGFI_ATTRIBUTES の縦断シナリオ。
 *
 * C: の根に si.attr を作り、拡張子と属性を変えたファイルと、中身を変えたディレクトリを尋ねる。SHFILEINFOA は
 * 呼ぶ前に 0xAA で埋め、属性の欄を書く。道筋は書かない。各呼び出しの前に最後のエラーを 0x1234 にする。在るものの属性を問う呼び出しは
 * 成功のあとの最後のエラーが実行ごとに違う (0、0xea、0x12a) ので、失敗と属性だけの呼び出しでだけ書く。
 */
#include "out.h"

typedef unsigned int UINT;

typedef struct {
    HANDLE icon;
    int index;
    DWORD attributes;
    char display[260];
    char type[80];
} FILEINFO;

IMPORT DWORD WINAPI SHGetFileInfoA(LPCSTR path, DWORD attributes, FILEINFO *info, UINT size, UINT flags);
IMPORT BOOL WINAPI CreateDirectoryA(LPCSTR name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(LPCSTR name);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);

#define MARK 0x1234
#define USE 0x10u
#define DISPLAY 0x200u
#define TYPE 0x400u
#define ATTRIBUTES 0x800u
#define NORMAL 0x80u
#define DIRECTORY 0x10u


IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);

#define SPECIFIED 0x20000u

static FILEINFO info;

static void ask(const char *name, LPCSTR file, DWORD attributes, UINT flags) {
    unsigned char *bytes = (unsigned char *)&info;
    DWORD i, value, error;
    for (i = 0; i < sizeof info; i++) {
        bytes[i] = 0xAA;
    }
    SetLastError(MARK);
    value = SHGetFileInfoA(file, attributes, &info, sizeof info, flags);
    error = GetLastError();
    put(name);
    put("=");
    put_hex(value != 0);
    if (value == 0 || (flags & USE) != 0) {
        put(" error=");
        put_hex(error);
    }
    if (info.attributes != 0xAAAAAAAAu) {
        put(" attributes=");
        put_hex(info.attributes);
    }
    put("\r\n");
}

/* dwAttributes に問う組を入れ、SHGFI_ATTR_SPECIFIED を足して尋ねる。 */
static void asked(LPCSTR file, DWORD mask) {
    DWORD value;
    info.attributes = mask;
    value = SHGetFileInfoA(file, 0, &info, sizeof info, ATTRIBUTES | SPECIFIED);
    put(file);
    put(" ");
    put_hex(mask);
    put("=");
    put_hex(value != 0);
    put(" attributes=");
    put_hex(info.attributes);
    put("\r\n");
}

static const DWORD MASKS[] = {
    0, 0x1, 0x10, 0x40, 0x177, 0x10000, 0x40000, 0x80000, 0x400000, 0x20000000, 0x40000000, 0x80000000u, 0x55555555, 0xFFFFFFFFu,
};

static void create(const char *name, DWORD attributes) {
    DWORD written = 0;
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, "x", 1, &written, NULL);
    CloseHandle(file);
    SetFileAttributesA(name, attributes);
}

static const char *const NAMES[] = {
    "a.txt", "a.exe", "a.dll", "a.zip", "a.lnk", "a.bat", "a.sakeq", "plain", "a.cab", "a.url",
    "a.7z", "a.rar", "a.tar", "a.gz", "a.tgz", "a.jpg", "a.ini", "a.pif", "a.scf", "a.website", "a.theme", "a.library-ms", "a.search-ms", "B.ZIP",
    "a.bz2", "a.tbz2", "a.xz", "a.txz", "a.zst", "a.tzst",
};

#define COUNT (sizeof NAMES / sizeof *NAMES)

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shattr: start\r\n");
    SetCurrentDirectoryA("C:\\");
    CreateDirectoryA("si.attr", NULL);
    SetCurrentDirectoryA("si.attr");
    for (i = 0; i < COUNT; i++) {
        create(NAMES[i], 0x80);
    }
    create("ro.txt", 0x01);
    create("hid.txt", 0x02);
    create("sys.txt", 0x04);
    create("arc.txt", 0x20);
    create("rohid.txt", 0x03);
    CreateDirectoryA("empty", NULL);
    CreateDirectoryA("files", NULL);
    create("files\\f.txt", 0x80);
    CreateDirectoryA("subs", NULL);
    CreateDirectoryA("subs\\inner", NULL);
    CreateDirectoryA("hidden", NULL);
    SetFileAttributesA("hidden", 0x02);
    CreateDirectoryA("rodir", NULL);
    SetFileAttributesA("rodir", 0x01);
    CreateDirectoryA("sysdir", NULL);
    SetFileAttributesA("sysdir", 0x04);
    CreateDirectoryA("over", NULL);
    CreateDirectoryA("over\\hidden", NULL);
    SetFileAttributesA("over\\hidden", 0x02);

    CreateDirectoryA("zipped", NULL);
    create("zipped\\f.zip", 0x80);
    CreateDirectoryA("over2", NULL);
    CreateDirectoryA("over2\\sys", NULL);
    SetFileAttributesA("over2\\sys", 0x04);

    ask("first", "a.txt", 0, ATTRIBUTES);
    ask("again", "a.txt", 0, ATTRIBUTES);
    for (i = 0; i < COUNT; i++) {
        put(NAMES[i]);
        ask(" file", NAMES[i], 0, ATTRIBUTES);
    }
    ask("read only", "ro.txt", 0, ATTRIBUTES);
    ask("hidden", "hid.txt", 0, ATTRIBUTES);
    ask("system", "sys.txt", 0, ATTRIBUTES);
    ask("archive bit", "arc.txt", 0, ATTRIBUTES);
    ask("read only hidden", "rohid.txt", 0, ATTRIBUTES);
    ask("empty directory", "empty", 0, ATTRIBUTES);
    ask("directory with a file", "files", 0, ATTRIBUTES);
    ask("directory with a directory", "subs", 0, ATTRIBUTES);
    ask("hidden directory", "hidden", 0, ATTRIBUTES);
    ask("read only directory", "rodir", 0, ATTRIBUTES);
    ask("system directory", "sysdir", 0, ATTRIBUTES);
    ask("directory with a hidden directory", "over", 0, ATTRIBUTES);
    ask("own directory", ".", 0, ATTRIBUTES);
    ask("missing", "none.txt", 0, ATTRIBUTES);
    ask("missing path", "none\\a.txt", 0, ATTRIBUTES);
    ask("empty name", "", 0, ATTRIBUTES);
    ask("directory with a zip", "zipped", 0, ATTRIBUTES);
    ask("directory with a system directory", "over2", 0, ATTRIBUTES);
    for (i = 0; i < sizeof MASKS / sizeof *MASKS; i++) {
        asked("ro.txt", MASKS[i]);
        asked("hid.txt", MASKS[i]);
        asked("a.zip", MASKS[i]);
        asked("a.lnk", MASKS[i]);
        asked("subs", MASKS[i]);
        asked("hidden", MASKS[i]);
    }
    SetCurrentDirectoryA("empty");
    ask("empty name in an empty directory", "", 0, ATTRIBUTES);
    ask("own empty directory", ".", 0, ATTRIBUTES);
    SetCurrentDirectoryA("..");
    ask("root", "C:\\", 0, ATTRIBUTES);
    ask("windows", "C:\\Windows", 0, ATTRIBUTES);
    ask("system32", "C:\\Windows\\System32", 0, ATTRIBUTES);
    ask("programs", "C:\\Program Files (x86)", 0, ATTRIBUTES);
    ask("users", "C:\\Users", 0, ATTRIBUTES);
    ask("with names", "a.txt", 0, ATTRIBUTES | DISPLAY | TYPE);
    ask("directory with names", "empty", 0, ATTRIBUTES | DISPLAY);
    ask("by attributes", "a.txt", 0x80, ATTRIBUTES | USE);
    ask("by directory attributes", "d", 0x10, ATTRIBUTES | USE);
    ask("by attributes with names", "a.txt", 0x80, ATTRIBUTES | USE | DISPLAY | TYPE);

    DeleteFileA("zipped\\f.zip");
    RemoveDirectoryA("zipped");
    SetFileAttributesA("over2\\sys", 0x80);
    RemoveDirectoryA("over2\\sys");
    RemoveDirectoryA("over2");
    RemoveDirectoryA("over\\hidden");
    RemoveDirectoryA("over");
    SetFileAttributesA("sysdir", 0x80);
    RemoveDirectoryA("sysdir");
    DeleteFileA("files\\f.txt");
    RemoveDirectoryA("files");
    RemoveDirectoryA("subs\\inner");
    RemoveDirectoryA("subs");
    RemoveDirectoryA("empty");
    SetFileAttributesA("hidden", 0x80);
    RemoveDirectoryA("hidden");
    SetFileAttributesA("rodir", 0x80);
    RemoveDirectoryA("rodir");
    for (i = 0; i < COUNT; i++) {
        DeleteFileA(NAMES[i]);
    }
    SetFileAttributesA("ro.txt", 0x80);
    SetFileAttributesA("hid.txt", 0x80);
    SetFileAttributesA("sys.txt", 0x80);
    SetFileAttributesA("rohid.txt", 0x80);
    DeleteFileA("ro.txt");
    DeleteFileA("hid.txt");
    DeleteFileA("sys.txt");
    DeleteFileA("arc.txt");
    DeleteFileA("rohid.txt");
    SetCurrentDirectoryA("..");
    RemoveDirectoryA("si.attr");
    put("shattr: done\r\n");
    ExitProcess(42);
}
