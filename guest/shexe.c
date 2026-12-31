/*
 * shell32 の SHGetFileInfoA の SHGFI_EXETYPE の縦断シナリオ。
 *
 * 自分のディレクトリに si.exe.dir を作り、ヘッダーの形と拡張子を変えたファイルを書いて尋ねる。SHFILEINFOA は呼ぶ前に
 * 0xAA で埋め、触れた欄だけを書く。道筋は書かない。各呼び出しの前に最後のエラーを 0x1234 にする。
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
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);

#define MARK 0x1234
#define USE 0x10u
#define DISPLAY 0x200u
#define TYPE 0x400u
#define EXETYPE 0x2000u
#define NORMAL 0x80u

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
    put_hex(flags & EXETYPE ? value : value != 0);
    put(" error=");
    put_hex(error);
    if (flags != EXETYPE) {
        if (info.icon != (HANDLE)0xAAAAAAAAu) {
            put(" icon=");
            put_hex(info.icon != NULL);
        }
        if ((DWORD)info.index != 0xAAAAAAAAu) {
            put(" index=");
            put_hex((DWORD)info.index);
        }
        if (info.attributes != 0xAAAAAAAAu) {
            put(" attributes=");
            put_hex(info.attributes);
        }
        if ((unsigned char)info.display[0] != 0xAA) {
            put(" display=[");
            put(info.display);
            put("]");
        }
        if ((unsigned char)info.type[0] != 0xAA) {
            put(" type=[");
            put(info.type);
            put("]");
        }
        put("\r\n");
    }
}

static unsigned char image[1024];

static void word(DWORD at, DWORD value) {
    image[at] = (unsigned char)value;
    image[at + 1] = (unsigned char)(value >> 8);
}

static void blank(void) {
    DWORD i;
    for (i = 0; i < sizeof image; i++) {
        image[i] = 0;
    }
    image[0] = 'M';
    image[1] = 'Z';
    image[0x3C] = 0x80;
}

/* 0x80 に PE のヘッダーを置く。optional は PE32 (0x10B) か PE32+ (0x20B)。 */
static void portable(DWORD machine, DWORD optional, DWORD characteristics, DWORD subsystem, DWORD major, DWORD minor) {
    blank();
    image[0x80] = 'P';
    image[0x81] = 'E';
    word(0x84, machine);
    word(0x94, optional == 0x20Bu ? 0xF0u : 0xE0u);
    word(0x96, characteristics);
    word(0x98, optional);
    word(0x98 + 48, major);
    word(0x98 + 50, minor);
    word(0x98 + 68, subsystem);
}

static void write(const char *name, DWORD size) {
    DWORD written = 0;
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, image, size, &written, NULL);
    CloseHandle(file);
}

static void probe(const char *label, const char *name, DWORD size) {
    write(name, size);
    ask(label, name, 0, EXETYPE);
    DeleteFileA(name);
}

static const char *const NAMES[] = {
    "p.exe", "p.EXE", "p.com", "p.bat", "p.cmd", "p.scr", "p.dll", "p.pif", "p.dat", "p", "p.exe.txt",
};

void entry(void) {
    static char self[260];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shexe: start\r\n");
    CreateDirectoryA("si.exe.dir", NULL);
    SetCurrentDirectoryA("si.exe.dir");

    portable(0x14C, 0x10B, 0x102, 2, 4, 0);
    probe("gui 4.0", "a.exe", 1024);
    portable(0x14C, 0x10B, 0x102, 2, 3, 10);
    probe("gui 3.10", "a.exe", 1024);
    portable(0x14C, 0x10B, 0x102, 2, 6, 1);
    probe("gui 6.1", "a.exe", 1024);
    portable(0x14C, 0x10B, 0x102, 2, 10, 0);
    probe("gui 10.0", "a.exe", 1024);
    portable(0x14C, 0x10B, 0x102, 3, 4, 0);
    probe("console 4.0", "a.exe", 1024);
    portable(0x14C, 0x10B, 0x102, 3, 6, 0);
    probe("console 6.0", "a.exe", 1024);
    portable(0x14C, 0x10B, 0x102, 1, 6, 0);
    probe("native", "a.exe", 1024);
    portable(0x14C, 0x10B, 0x102, 7, 6, 0);
    probe("posix", "a.exe", 1024);
    portable(0x14C, 0x10B, 0x102, 9, 6, 0);
    probe("ce", "a.exe", 1024);
    portable(0x14C, 0x10B, 0x102, 0, 6, 0);
    probe("unknown subsystem", "a.exe", 1024);
    portable(0x14C, 0x10B, 0x2102, 2, 6, 0);
    probe("library", "a.exe", 1024);
    portable(0x8664, 0x20B, 0x22, 2, 6, 0);
    probe("x64 gui", "a.exe", 1024);
    portable(0x8664, 0x20B, 0x22, 3, 6, 0);
    probe("x64 console", "a.exe", 1024);
    portable(0xAA64, 0x20B, 0x22, 2, 6, 2);
    probe("arm64 gui", "a.exe", 1024);
    portable(0x200, 0x20B, 0x22, 2, 6, 0);
    probe("ia64 gui", "a.exe", 1024);
    portable(0x14C, 0x10B, 0x100, 2, 6, 0);
    probe("not marked executable", "a.exe", 1024);
    portable(0x14C, 0x10B, 0x102, 2, 6, 0);
    probe("cut after signature", "a.exe", 0x84);
    portable(0x14C, 0x10B, 0x102, 2, 6, 0);
    probe("cut before subsystem", "a.exe", 0x98 + 48);
    portable(0x14C, 0x10B, 0x102, 2, 6, 0);
    probe("cut after headers", "a.exe", 0x98 + 0xE0);

    blank();
    image[0x3C] = 0;
    probe("dos only", "a.exe", 64);
    blank();
    probe("offset past the end", "a.exe", 64);
    blank();
    probe("offset to zeros", "a.exe", 1024);
    blank();
    image[0x80] = 'N';
    image[0x81] = 'E';
    image[0x80 + 0x36] = 2;
    word(0x80 + 0x3E, 0x030A);
    probe("new executable windows 3.10", "a.exe", 1024);
    image[0x80 + 0x36] = 1;
    probe("new executable os2", "a.exe", 1024);
    image[0x80 + 0x36] = 2;
    word(0x80 + 0x0C, 0x8000);
    probe("new executable library", "a.exe", 1024);
    blank();
    image[0x80] = 'L';
    image[0x81] = 'E';
    probe("linear executable", "a.exe", 1024);
    blank();
    probe("two bytes", "a.exe", 2);
    probe("one byte", "a.exe", 1);
    probe("empty", "a.exe", 0);
    image[0] = 'Z';
    image[1] = 'M';
    probe("reversed mark", "a.exe", 64);
    image[0] = 'e';
    image[1] = 'c';
    probe("text com", "a.com", 64);
    probe("text bat", "a.bat", 64);
    probe("text cmd", "a.cmd", 64);
    probe("text pif", "a.pif", 64);

    portable(0x14C, 0x10B, 0x102, 2, 5, 1);
    for (i = 0; i < sizeof NAMES / sizeof *NAMES; i++) {
        probe(NAMES[i], NAMES[i], 1024);
    }

    write("a.exe", 1024);
    ask("with names", "a.exe", 0, EXETYPE | DISPLAY | TYPE);
    ask("with attributes use", "a.exe", NORMAL, EXETYPE | USE);
    DeleteFileA("a.exe");
    ask("directory", ".", 0, EXETYPE);
    ask("missing", "none.exe", 0, EXETYPE);
    GetModuleFileNameA(NULL, self, sizeof self);
    ask("self", self, 0, EXETYPE);


    portable(0x14C, 0x10B, 0x102, 2, 6, 0);
    probe("headers one byte short", "a.exe", 0x80 + 0xF7);
    portable(0x14C, 0x10B, 0x102, 2, 6, 0);
    probe("headers exactly", "a.exe", 0x80 + 0xF8);
    portable(0x8664, 0x20B, 0x22, 2, 6, 0);
    probe("x64 headers of 32 bit length", "a.exe", 0x80 + 0xF8);
    portable(0x8664, 0x20B, 0x22, 2, 6, 0);
    probe("x64 headers one byte short of 32 bit length", "a.exe", 0x80 + 0xF7);
    blank();
    probe("zeros with headers one byte short", "a.exe", 0x80 + 0xF7);
    blank();
    probe("zeros with four bytes at offset", "a.exe", 0x84);
    blank();
    image[0x3C] = 0;
    probe("dos header one byte short", "a.exe", 63);
    blank();
    image[0x3C] = 0;
    probe("mark and nothing", "a.exe", 3);
    blank();
    image[0x3F] = 0x80;
    probe("negative offset", "a.exe", 1024);
    for (i = 0; i < 6; i++) {
        static const unsigned char TARGETS[] = {0, 1, 3, 4, 5, 0x81};
        blank();
        image[0x80] = 'N';
        image[0x81] = 'E';
        image[0x80 + 0x36] = TARGETS[i];
        word(0x80 + 0x3E, 0x0400);
        put_hex(TARGETS[i]);
        probe(" new executable target", "a.exe", 1024);
    }
    blank();
    image[0x80] = 'N';
    image[0x81] = 'E';
    image[0x80 + 0x36] = 2;
    word(0x80 + 0x3E, 0x030A);
    probe("new executable cut", "a.exe", 0x80 + 0x3F);
    probe("new executable header exactly", "a.exe", 0x80 + 0x40);

    ask("missing bat", "none.bat", 0, EXETYPE);
    ask("missing com", "none.com", 0, EXETYPE);
    ask("missing text", "none.txt", 0, EXETYPE);
    ask("missing directory of bat", "none\\a.bat", 0, EXETYPE);
    CreateDirectoryA("d.exe", NULL);
    ask("directory named exe", "d.exe", 0, EXETYPE);
    RemoveDirectoryA("d.exe");
    CreateDirectoryA("d.bat", NULL);
    ask("directory named bat", "d.bat", 0, EXETYPE);
    RemoveDirectoryA("d.bat");
    portable(0x14C, 0x10B, 0x102, 2, 6, 0);
    write("a.exe", 1024);
    {
        HANDLE held = CreateFileA("a.exe", 0x40000000u, 0, NULL, 3, 0x80, NULL);
        ask("held without sharing", "a.exe", 0, EXETYPE);
        CloseHandle(held);
    }
    SetFileAttributesA("a.exe", 1);
    ask("read only", "a.exe", 0, EXETYPE);
    SetFileAttributesA("a.exe", 0x80);
    DeleteFileA("a.exe");

    SetCurrentDirectoryA("..");
    RemoveDirectoryA("si.exe.dir");
    put("shexe: done\r\n");
    ExitProcess(42);
}
