/*
 * shell32 のファイルとディレクトリの縦断シナリオ (SHCreateDirectory・SHCreateDirectoryExA・SHCreateDirectoryExW・
 * SHFileOperationA・SHFileOperationW・DragQueryFileA・DragQueryFileW・DragFinish・SHGetFolderPathA・SHGetSpecialFolderPathW・
 * SHGetKnownFolderPath・ILFree・ShellExecuteA・ShellExecuteW の失敗)。
 *
 * - make: 途中のディレクトリを作ること・在る名前・ファイルの名前・相対の名前。
 * - operate: 写す・移す・消す・名前を変える、の旗と元の並びごと。窓を出さない旗だけを使う。
 * - drop: 自分で組み立てたファイルの並びの読み取り。
 * - folder: 利用者で変わらない部分 (終わりの名前) と、違う番号。
 * - execute: 無いファイルを開く答え。
 */
#include "out.h"

typedef unsigned short WCHAR;
#pragma pack(push, 1)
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
#pragma pack(pop)
typedef struct {
    DWORD offset;
    LONG x;
    LONG y;
    BOOL outside;
    BOOL wide;
} DROP;

IMPORT int WINAPI SHCreateDirectory(HANDLE window, const WCHAR *path);
IMPORT int WINAPI SHCreateDirectoryExA(HANDLE window, LPCSTR path, LPVOID security);
IMPORT int WINAPI SHCreateDirectoryExW(HANDLE window, const WCHAR *path, LPVOID security);
IMPORT int WINAPI SHFileOperationA(OPERATION *operation);
IMPORT int WINAPI SHFileOperationW(OPERATION *operation);
IMPORT DWORD WINAPI DragQueryFileA(HANDLE drop, DWORD index, char *name, DWORD size);
IMPORT DWORD WINAPI DragQueryFileW(HANDLE drop, DWORD index, WCHAR *name, DWORD size);
IMPORT void WINAPI DragFinish(HANDLE drop);
IMPORT LONG WINAPI SHGetFolderPathA(HANDLE window, int folder, HANDLE token, DWORD flags, char *path);
IMPORT BOOL WINAPI SHGetSpecialFolderPathW(HANDLE window, WCHAR *path, int folder, BOOL create);
IMPORT LONG WINAPI SHGetKnownFolderPath(const DWORD *id, DWORD flags, HANDLE token, WCHAR **path);
IMPORT void WINAPI ILFree(LPVOID list);
IMPORT HANDLE WINAPI ShellExecuteA(HANDLE window, LPCSTR verb, LPCSTR file, LPCSTR parameters, LPCSTR directory, int show);
IMPORT HANDLE WINAPI ShellExecuteW(HANDLE window, const WCHAR *verb, const WCHAR *file, const WCHAR *parameters, const WCHAR *directory, int show);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *path);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT HANDLE WINAPI GlobalAlloc(DWORD flags, DWORD size);
IMPORT LPVOID WINAPI GlobalLock(HANDLE memory);
IMPORT BOOL WINAPI GlobalUnlock(HANDLE memory);
IMPORT DWORD WINAPI GlobalFlags(HANDLE memory);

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

static void directories(void) {
    static const char *const NAMES[] = {"sf\\a\\b\\c", "sf\\a\\b\\c", "sf\\a\\b", "sf\\file", "sf\\file\\under", "sf\\trail\\", "sf\\bad*name", "sf\\con", "sf\\dots\\..\\up"};
    DWORD i;
    make("sf\\file");
    for (i = 0; i < COUNT(NAMES); i++) {
        put("make [");
        put(NAMES[i]);
        put("]");
        SetLastError(MARK);
        answer(" a", (DWORD)SHCreateDirectoryExA(NULL, full(NAMES[i]), NULL));
        SetLastError(MARK);
        answer(" w", (DWORD)SHCreateDirectoryExW(NULL, widened(full(NAMES[i])), NULL));
        SetLastError(MARK);
        answer(" plain", (DWORD)SHCreateDirectory(NULL, widened(full(NAMES[i]))));
        put("\r\n");
    }
    SetLastError(MARK);
    answer("make relative", (DWORD)SHCreateDirectoryExA(NULL, "sf\\relative", NULL));
    SetLastError(MARK);
    answer(" empty", (DWORD)SHCreateDirectoryExA(NULL, "", NULL));
    SetLastError(MARK);
    answer(" null", (DWORD)SHCreateDirectoryExA(NULL, NULL, NULL));
    SetLastError(MARK);
    answer(" drive", (DWORD)SHCreateDirectoryExA(NULL, "Q:\\none\\x", NULL));
    there("sf\\relative");
    there("sf\\dots");
    there("sf\\up");
    there("sf\\trail");
    put("\r\n");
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
    put_value(" mappings", (DWORD)operation.mappings);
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

static HANDLE dropped(BOOL wide) {
    static const char NAMES[] = "C:\\one.txt\0C:\\dir\\\x82\xA0\0last\0";
    HANDLE memory = GlobalAlloc(0x42, sizeof(DROP) + 2 * sizeof NAMES);
    DROP *drop = (DROP *)GlobalLock(memory);
    DWORD i;
    drop->offset = sizeof(DROP);
    drop->wide = wide;
    for (i = 0; i < sizeof NAMES; i++) {
        if (wide) {
            ((WCHAR *)(void *)(drop + 1))[i] = (unsigned char)NAMES[i];
        } else {
            ((char *)(drop + 1))[i] = NAMES[i];
        }
    }
    GlobalUnlock(memory);
    return memory;
}

static void drops(void) {
    static const DWORD SIZES[] = {0, 1, 4, 11, 40};
    static char name[80];
    DWORD wide;
    DWORD index;
    DWORD i;
    DWORD k;
    for (wide = 0; wide < 2; wide++) {
        HANDLE drop = dropped((BOOL)wide);
        put_value("drop wide", wide);
        SetLastError(MARK);
        answer(" count", DragQueryFileA(drop, 0xFFFFFFFFu, NULL, 0));
        SetLastError(MARK);
        answer(" count w", DragQueryFileW(drop, 0xFFFFFFFFu, NULL, 0));
        put("\r\n");
        for (index = 0; index < 4; index++) {
            put_value("drop name", index);
            SetLastError(MARK);
            answer(" length", DragQueryFileA(drop, index, NULL, 0));
            SetLastError(MARK);
            answer(" length w", DragQueryFileW(drop, index, NULL, 40));
            for (i = 0; i < COUNT(SIZES); i++) {
                for (k = 0; k < sizeof name; k++) {
                    name[k] = '~';
                }
                name[79] = 0;
                put_value(" size", SIZES[i]);
                put_value(" a", DragQueryFileA(drop, index, name, SIZES[i]));
                put(" [");
                name[12] = 0;
                put(index == 1 ? "" : name);
                put("]");
                put_value(" w", DragQueryFileW(drop, index, (WCHAR *)(void *)name, SIZES[i]));
            }
            put("\r\n");
        }
        DragFinish(drop);
        put_value("drop finished", GlobalFlags(drop));
        put("\r\n");
    }
}

/* 道筋の、最後の二つの部分。 */
static void tail(const char *path) {
    DWORD i;
    DWORD seen = 0;
    for (i = length(path); i > 0; i--) {
        if (path[i - 1] == '\\' && ++seen == 2) {
            break;
        }
    }
    put(" [");
    put(path + i);
    put("]");
}

static void folders(void) {
    static const DWORD KNOWN[][4] = {
        {0xFDD39AD0u, 0x46AF238Fu, 0x85C8B4ADu, 0xC7D86DFBu}, /* 違う番号 */
        {0xFDD39AD0u, 0x46AF238Fu, 0x853D7DADu, 0xBF38E1C2u}, /* 書類 */
        {0x4C5C32FFu, 0x43B0BB9Du, 0x9F85E0B5u, 0x643F0A5Fu}, /* 違う番号 */
        {0x3EB685DBu, 0x4CF665F9u, 0xE3703AA0u, 0x653D9F2Du}, /* 移動する利用者のデータ */
        {0xF1B32785u, 0x4FCF6FBAu, 0x8E559D9Du, 0x91157FF0u}, /* 利用者のデータ */
    };
    static WCHAR wide[260];
    static char path[260];
    int folder;
    DWORD i;
    DWORD k;
    for (folder = 0; folder < 0x40; folder++) {
        LONG result;
        put_value("folder", (DWORD)folder);
        path[0] = '~';
        path[1] = 0;
        SetLastError(MARK);
        result = SHGetFolderPathA(NULL, folder, NULL, 0, path);
        put_value(" a", (DWORD)result);
        tail(path);
        wide[0] = '~';
        wide[1] = 0;
        SetLastError(MARK);
        put_value(" special", (DWORD)SHGetSpecialFolderPathW(NULL, wide, folder, FALSE));
        for (k = 0; wide[k] != 0; k++) {
            path[k] = (char)wide[k];
        }
        path[k] = 0;
        tail(path);
        put("\r\n");
    }
    path[0] = '~';
    path[1] = 0;
    put_value("folder flags", (DWORD)SHGetFolderPathA(NULL, 5, NULL, 2, path));
    tail(path);
    put_value(" default", (DWORD)SHGetFolderPathA(NULL, 5, NULL, 1, path));
    tail(path);
    put_value(" create", (DWORD)SHGetFolderPathA(NULL, 0x801A, NULL, 0, path));
    tail(path);
    put("\r\n");
    for (i = 0; i < COUNT(KNOWN); i++) {
        WCHAR *got = (WCHAR *)0xCDCDCDCDu;
        put_value("known", i);
        put_value(" result", (DWORD)SHGetKnownFolderPath(KNOWN[i], 0, NULL, &got));
        put_value(" null", got == NULL);
        if (got != NULL && got != (WCHAR *)0xCDCDCDCDu) {
            for (k = 0; got[k] != 0; k++) {
                path[k] = (char)got[k];
            }
            path[k] = 0;
            tail(path);
        }
        put("\r\n");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shellfile: start\r\n");
    GetCurrentDirectoryA(sizeof here, here);
    CreateDirectoryA("sf", NULL);
    directories();
    operations();
    drops();
    folders();
    ILFree(NULL);
    SetLastError(MARK);
    answer("execute missing", (DWORD)ShellExecuteA(NULL, "open", "sake-none.exe", NULL, NULL, 0));
    SetLastError(MARK);
    answer(" directory", (DWORD)ShellExecuteA(NULL, NULL, "none\\sake-none.exe", NULL, NULL, 0));
    SetLastError(MARK);
    answer(" wide", (DWORD)ShellExecuteW(NULL, NULL, widened("sake-none.exe\0"), NULL, NULL, 0));
    put("\r\n");
    operate("clean", 3, "sf", NULL, 0);
    there("sf");
    put("\r\nshellfile: end\r\n");
    ExitProcess(42);
}
