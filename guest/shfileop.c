/*
 * shell32 のファイルとディレクトリの操作 (SHFileOperationA・SHFileOperationW) の縦断シナリオ。
 *
 * 機能 (移す・写す・消す・名前を変える) と旗と元の並びの形ごとに、戻り値・最後のエラー・aborted・mappings と、
 * 後に残るファイルとディレクトリを書く。窓を出さない旗だけを使う。
 */
#include "out.h"

typedef unsigned short WCHAR;
/* shellapi.h は 32 ビットだけ詰めて並べる。 */
#ifndef _WIN64
#pragma pack(push, 1)
#endif
typedef struct {
    HANDLE window;
    DWORD function;
    const void *from;
    const void *to;
    unsigned short flags;
    BOOL aborted;
    LPVOID mappings;
    const void *title;
} OPERATION;
#ifndef _WIN64
#pragma pack(pop)
#endif

IMPORT int WINAPI SHFileOperationA(OPERATION *operation);
IMPORT int WINAPI SHFileOperationW(OPERATION *operation);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *path);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);

#define MARK 1234u
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))
#define QUIET (0x4u | 0x10u | 0x400u | 0x200u)

static char here[260];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put_value(name, value);
    put_value(" error", error);
}

static const WCHAR *widened(const char *text) {
    static WCHAR wide[4][600];
    static DWORD turn;
    DWORD i;
    turn = (turn + 1) & 3;
    for (i = 0; text[i] != 0 || text[i + 1] != 0; i++) {
        wide[turn][i] = (unsigned char)text[i];
    }
    wide[turn][i] = wide[turn][i + 1] = 0;
    return wide[turn];
}

/* 現在のディレクトリに `tail` を続ける。`|` は名前の区切り (0) で、終わりに 0 を二つ置く。 */
static const char *full(const char *tail) {
    static char paths[2][600];
    static DWORD turn;
    char *path = paths[turn ^= 1];
    DWORD at = 0;
    DWORD i;
    BOOL start = TRUE;
    for (;; tail++) {
        if (start && *tail != 0) {
            for (i = 0; here[i] != 0; i++) {
                path[at++] = here[i];
            }
            path[at++] = '\\';
            start = FALSE;
        }
        if (*tail == 0) {
            path[at] = path[at + 1] = 0;
            return path;
        }
        if (*tail == '|') {
            path[at++] = 0;
            start = TRUE;
        } else {
            path[at++] = *tail;
        }
    }
}

static void make(const char *name) {
    DWORD done;
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    WriteFile(file, "sake", 4, &done, NULL);
    CloseHandle(file);
}

static void there(const char *name) {
    DWORD attributes = GetFileAttributesA(name);
    put(" ");
    put(name);
    put(attributes == 0xFFFFFFFFu ? ":-" : attributes & 0x10 ? ":d" : ":f");
}

static void operate(const char *name, DWORD function, const char *from, const char *to, DWORD flags) {
    OPERATION operation;
    int result;
    operation.window = NULL;
    operation.function = function;
    operation.from = from == NULL ? NULL : full(from);
    operation.to = to == NULL ? NULL : full(to);
    operation.flags = (unsigned short)(QUIET | flags);
    operation.aborted = (BOOL)0xCDCDCDCDu;
    operation.mappings = (LPVOID)0xCDCDCDCDu;
    operation.title = NULL;
    put("operate ");
    put(name);
    put_value(" function", function);
    put_value(" flags", flags);
    SetLastError(MARK);
    result = SHFileOperationA(&operation);
    answer(" result", (DWORD)result);
    put_value(" aborted", (DWORD)operation.aborted);
    put_value(" mappings", (DWORD)(__SIZE_TYPE__)operation.mappings);
}

static void end(void) {
    put("\r\n");
}

static void operations(void) {
    OPERATION wide;
    make("sf\\one");
    make("sf\\two");
    operate("copy", 2, "sf\\one", "sf\\copied", 0);
    there("sf\\one");
    there("sf\\copied");
    end();
    operate("copy over", 2, "sf\\two", "sf\\copied", 0);
    end();
    operate("copy into", 2, "sf\\one|sf\\two", "sf\\a", 0);
    there("sf\\a\\one");
    there("sf\\a\\two");
    end();
    operate("copy into new", 2, "sf\\one|sf\\two", "sf\\made\\deep", 0);
    there("sf\\made\\deep\\one");
    there("sf\\made\\deep");
    end();
    operate("copy many names", 2, "sf\\one|sf\\two", "sf\\m1|sf\\m2", 1);
    there("sf\\m1");
    there("sf\\m2");
    end();
    operate("copy wild", 2, "sf\\*o*", "sf\\wild", 0);
    there("sf\\wild\\one");
    there("sf\\wild\\two");
    there("sf\\wild\\copied");
    end();
    operate("copy files only", 2, "sf\\a", "sf\\only", 0x80);
    there("sf\\only");
    end();
    operate("copy tree", 2, "sf\\a", "sf\\tree", 0);
    there("sf\\tree\\one");
    there("sf\\tree\\b\\c");
    end();
    operate("copy missing", 2, "sf\\none", "sf\\x", 0);
    end();
    operate("copy same", 2, "sf\\one", "sf\\one", 0);
    end();
    operate("copy rename", 2, "sf\\one", "sf\\two", 8);
    there("sf\\two - Copy");
    there("sf\\one - Copy");
    end();
    operate("move", 1, "sf\\copied", "sf\\moved", 0);
    there("sf\\copied");
    there("sf\\moved");
    end();
    operate("move tree", 1, "sf\\tree", "sf\\tree2", 0);
    there("sf\\tree");
    there("sf\\tree2\\b\\c");
    end();
    operate("rename", 4, "sf\\moved", "sf\\named", 0);
    there("sf\\named");
    end();
    operate("rename many", 4, "sf\\one|sf\\two", "sf\\r1|sf\\r2", 1);
    there("sf\\r1");
    end();
    operate("rename missing", 4, "sf\\none", "sf\\r1", 0);
    end();
    operate("delete", 3, "sf\\named", NULL, 0);
    there("sf\\named");
    end();
    operate("delete missing", 3, "sf\\named", NULL, 0);
    end();
    operate("delete missing wild", 3, "sf\\named*", NULL, 0);
    end();
    operate("delete tree", 3, "sf\\tree2", NULL, 0);
    there("sf\\tree2");
    end();
    operate("delete wild files", 3, "sf\\wild\\*", NULL, 0x80);
    there("sf\\wild\\one");
    there("sf\\wild");
    end();
    operate("bad function", 0, "sf\\one", "sf\\x", 0);
    end();
    operate("bad function", 5, "sf\\one", "sf\\x", 0);
    end();
    operate("null from", 3, NULL, NULL, 0);
    end();
    operate("empty from", 3, "", NULL, 0);
    end();
    make("sf\\wide");
    wide.window = NULL;
    wide.function = 3;
    wide.from = widened(full("sf\\wide"));
    wide.to = NULL;
    wide.flags = QUIET;
    wide.aborted = TRUE;
    wide.mappings = NULL;
    wide.title = NULL;
    SetLastError(MARK);
    answer("operate wide", (DWORD)SHFileOperationW(&wide));
    put_value(" aborted", (DWORD)wide.aborted);
    there("sf\\wide");
    end();
}


/* `full` を通さない名前 (現在のディレクトリから見る) の操作。終わりに 0 を二つ置く。 */
static void operate_relative(const char *name, DWORD function, const char *from, const char *to, DWORD flags) {
    static char names[2][100];
    OPERATION operation;
    int result;
    DWORD i;
    for (i = 0; from[i] != 0; i++) {
        names[0][i] = from[i];
    }
    names[0][i] = names[0][i + 1] = 0;
    for (i = 0; to != NULL && to[i] != 0; i++) {
        names[1][i] = to[i];
    }
    names[1][i] = names[1][i + 1] = 0;
    operation.window = NULL;
    operation.function = function;
    operation.from = names[0];
    operation.to = to == NULL ? NULL : names[1];
    operation.flags = (unsigned short)(QUIET | flags);
    operation.aborted = (BOOL)0xCDCDCDCDu;
    operation.mappings = (LPVOID)0xCDCDCDCDu;
    operation.title = NULL;
    put("operate ");
    put(name);
    put_value(" function", function);
    put_value(" flags", flags);
    SetLastError(MARK);
    result = SHFileOperationA(&operation);
    answer(" result", (DWORD)result);
    put_value(" aborted", (DWORD)operation.aborted);
    put_value(" mappings", (DWORD)(__SIZE_TYPE__)operation.mappings);
}

static void edges(void) {
    static const DWORD READ_ONLY = 1;
    CreateDirectoryA("ed", NULL);
    CreateDirectoryA("ed\\dir", NULL);
    CreateDirectoryA("ed\\into", NULL);
    make("ed\\one");
    make("ed\\two");
    make("ed\\x.txt");
    make("ed\\dir\\in");
    operate_relative("relative copy", 2, "ed\\one", "ed\\rel", 0);
    there("ed\\rel");
    end();
    operate("copy deep", 2, "ed\\one", "ed\\d1\\d2", 0);
    there("ed\\d1");
    there("ed\\d1\\d2");
    end();
    operate("copy trailing", 2, "ed\\one", "ed\\t\\", 0);
    there("ed\\t");
    there("ed\\t\\one");
    end();
    operate("copy dir into", 2, "ed\\dir", "ed\\into", 0);
    there("ed\\into\\dir\\in");
    end();
    operate("copy dir again", 2, "ed\\dir", "ed\\into", 0);
    end();
    operate("copy dir onto file", 2, "ed\\dir", "ed\\two", 0);
    there("ed\\two");
    end();
    make("ed\\two");
    operate("copy trailing into", 2, "ed\\one", "ed\\into\\", 0);
    there("ed\\into\\one");
    end();
    operate("copy into itself", 2, "ed\\dir", "ed\\dir\\sub", 0);
    there("ed\\dir\\sub");
    end();
    operate("copy one wild", 2, "ed\\tw*", "ed\\single", 0);
    there("ed\\single");
    there("ed\\single\\two");
    end();
    operate("copy wild none", 2, "ed\\zz*", "ed\\zz", 0);
    there("ed\\zz");
    end();
    operate("copy after wild none", 2, "ed\\one", "ed\\zz", 0);
    there("ed\\zz\\one");
    end();
    operate("copy wild none into", 2, "ed\\yy*", "ed\\into", 0);
    end();
    operate("copy wild none again", 2, "ed\\yy*", "ed\\yy", 0);
    there("ed\\yy");
    end();
    operate("copy some missing", 2, "ed\\one|ed\\none|ed\\two", "ed\\into", 0);
    there("ed\\into\\one");
    there("ed\\into\\two");
    end();
    operate("copy uneven", 2, "ed\\one|ed\\two", "ed\\uneven", 1);
    there("ed\\uneven");
    there("ed\\uneven\\one");
    end();
    operate("copy same rename", 2, "ed\\x.txt", "ed\\x.txt", 8);
    there("ed\\x - Copy.txt");
    end();
    operate("copy same rename again", 2, "ed\\x.txt", "ed\\x.txt", 8);
    there("ed\\x - Copy (2).txt");
    end();
    operate("copy rename fresh", 2, "ed\\x.txt", "ed\\y.txt", 8);
    there("ed\\y.txt");
    end();
    SetFileAttributesA("ed\\y.txt", READ_ONLY);
    operate("copy over read only", 2, "ed\\one", "ed\\y.txt", 0);
    end();
    SetFileAttributesA("ed\\y.txt", READ_ONLY);
    operate("delete read only", 3, "ed\\y.txt", NULL, 0);
    there("ed\\y.txt");
    end();
    operate("delete undo", 3, "ed\\x - Copy.txt", NULL, 0x40);
    there("ed\\x - Copy.txt");
    end();
    operate("delete some missing", 3, "ed\\x - Copy (2).txt|ed\\none|ed\\rel", NULL, 0);
    there("ed\\x - Copy (2).txt");
    there("ed\\rel");
    end();
    operate("move dir into", 1, "ed\\single", "ed\\into", 0);
    there("ed\\single");
    there("ed\\into\\single");
    there("ed\\into\\single\\two");
    end();
    operate("move over", 1, "ed\\rel", "ed\\one", 0);
    there("ed\\rel");
    there("ed\\one");
    end();
    operate("move wild", 1, "ed\\into\\*", "ed\\moved", 0);
    there("ed\\moved\\one");
    there("ed\\moved\\dir\\in");
    there("ed\\into");
    end();
    operate("rename elsewhere", 4, "ed\\two", "ed\\into\\two", 0);
    there("ed\\two");
    there("ed\\into\\two");
    end();
    operate("rename onto", 4, "ed\\x.txt", "ed\\one", 0);
    there("ed\\x.txt");
    end();
    make("ed\\two");
    operate("rename elsewhere there", 4, "ed\\two", "ed\\into\\two2", 0);
    there("ed\\two");
    there("ed\\into\\two2");
    end();
    operate("move onto dir file", 1, "ed\\renamed_none", "ed\\into", 0);
    end();
    operate("rename dir", 4, "ed\\dir", "ed\\renamed", 0);
    there("ed\\renamed\\in");
    end();

    make("ed\\x2");
    operate("move dir onto file there", 1, "ed\\renamed", "ed\\x2", 0);
    there("ed\\renamed");
    there("ed\\x2");
    end();
    operate("edges clean", 3, "ed", NULL, 0);
    there("ed");
    end();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shfileop: start\r\n");
    GetCurrentDirectoryA(sizeof here, here);
    CreateDirectoryA("sf", NULL);
    CreateDirectoryA("sf\\a", NULL);
    CreateDirectoryA("sf\\a\\b", NULL);
    CreateDirectoryA("sf\\a\\b\\c", NULL);
    operations();
    edges();
    operate("clean", 3, "sf", NULL, 0);
    there("sf");
    put("\r\nshfileop: end\r\n");
    ExitProcess(42);
}
