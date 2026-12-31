/*
 * SHFileOperationA の、行き先の無い呼び出し・ワイルドカードの行き先・数の合わない並び・ファイルの下の行き先と、
 * 残りの旗 (窓を出さない旗の有り無し、下へ下りない旗、名前の対応表を求める旗) の答え。窓を出さない形だけを呼ぶ。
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

IMPORT void WINAPI SHFreeNameMappings(LPVOID mappings);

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

static void operate_exact(const char *name, DWORD function, const char *from, const char *to, DWORD flags) {
    OPERATION operation;
    int result;
    operation.window = NULL;
    operation.function = function;
    operation.from = from == NULL ? NULL : full(from);
    operation.to = to == NULL ? NULL : full(to);
    operation.flags = (unsigned short)flags;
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


static void operate(const char *name, DWORD function, const char *from, const char *to, DWORD flags) {
    operate_exact(name, function, from, to, QUIET | flags);
}

/* `current` を通した名前を、現在のディレクトリを除いて書く。 */
static void put_below(const WCHAR *path, DWORD length) {
    char text[600];
    DWORD start = 0;
    DWORD i;
    while (here[start] != 0) {
        start++;
    }
    start++;
    for (i = 0; start + i < length && i < sizeof text - 1; i++) {
        text[i] = (char)path[start + i];
    }
    text[i] = 0;
    put(text);
}

typedef struct {
    char *old_path;
    char *new_path;
    int old_length;
    int new_length;
} MAPPING;

typedef struct {
    DWORD count;
    MAPPING *entries;
} MAPPINGS;

/* FOF_WANTMAPPINGHANDLE の答え: 旗、数、組ごとの長さと名前。 */
static void mapped(const char *name, DWORD function, const char *from, const char *to, DWORD flags) {
    OPERATION operation;
    MAPPINGS *mappings;
    DWORD i;
    int result;
    operation.window = NULL;
    operation.function = function;
    operation.from = full(from);
    operation.to = full(to);
    operation.flags = (unsigned short)(QUIET | 0x20u | flags);
    operation.aborted = (BOOL)0xCDCDCDCDu;
    operation.mappings = (LPVOID)0xCDCDCDCDu;
    operation.title = NULL;
    put("operate ");
    put(name);
    SetLastError(MARK);
    result = SHFileOperationA(&operation);
    answer(" result", (DWORD)result);
    put_value(" aborted", (DWORD)operation.aborted);
    mappings = (MAPPINGS *)operation.mappings;
    put_value(" null", mappings == NULL);
    if (mappings != NULL && operation.mappings != (LPVOID)0xCDCDCDCDu) {
        put_value(" count", mappings->count);
        for (i = 0; i < mappings->count; i++) {
            const WCHAR *old_path = (const WCHAR *)mappings->entries[i].old_path;
            const WCHAR *new_path = (const WCHAR *)mappings->entries[i].new_path;
            put(" [");
            put_below(old_path, (DWORD)mappings->entries[i].old_length);
            put(" > ");
            put_below(new_path, (DWORD)mappings->entries[i].new_length);
            put("]");
        }
        SHFreeNameMappings(operation.mappings);
    }
}

static void shapes(void) {
    make("sh\\one.txt");
    make("sh\\two.txt");
    make("sh\\file");
    operate("copy null to", 2, "sh\\one.txt", NULL, 0);
    end();
    operate("move null to", 1, "sh\\one.txt", NULL, 0);
    there("sh\\one.txt");
    end();
    operate("rename null to", 4, "sh\\one.txt", NULL, 0);
    there("sh\\one.txt");
    end();
    operate("copy empty to", 2, "sh\\one.txt", "", 0);
    there("one.txt");
    end();
    operate("copy wild to", 2, "sh\\one.txt", "sh\\d\\*", 0);
    there("sh\\d");
    there("sh\\d\\one.txt");
    end();
    operate("copy wild both", 2, "sh\\*.txt", "sh\\*.bak", 0);
    there("sh\\one.bak");
    there("sh\\two.bak");
    end();
    operate("copy wild to name", 2, "sh\\one.txt", "sh\\x?", 0);
    there("sh\\x");
    end();
    operate("rename wild", 4, "sh\\*.txt", "sh\\*.old", 0);
    there("sh\\one.txt");
    there("sh\\one.old");
    end();
    operate("rename wild source", 4, "sh\\tw*", "sh\\three", 0);
    there("sh\\two.txt");
    there("sh\\three");
    end();
    operate("rename wild target", 4, "sh\\one.txt", "sh\\four.*", 0);
    there("sh\\one.txt");
    there("sh\\four");
    end();
    make("sh\\one.txt");
    make("sh\\two.txt");
    operate("copy two three", 2, "sh\\one.txt|sh\\two.txt", "sh\\t1|sh\\t2|sh\\t3", 1);
    there("sh\\t1");
    there("sh\\t2");
    there("sh\\t3");
    end();
    operate("copy three two", 2, "sh\\one.txt|sh\\two.txt|sh\\file", "sh\\u1|sh\\u2", 1);
    there("sh\\u1");
    there("sh\\u2");
    there("sh\\u1\\one.txt");
    there("sh\\u2\\two.txt");
    end();
    operate("copy two without multi", 2, "sh\\one.txt|sh\\two.txt", "sh\\v1|sh\\v2", 0);
    there("sh\\v1");
    there("sh\\v1\\one.txt");
    there("sh\\v2");
    end();
    operate("copy one two", 2, "sh\\one.txt", "sh\\w1|sh\\w2", 1);
    there("sh\\w1");
    there("sh\\w2");
    end();
    operate("copy below file", 2, "sh\\one.txt", "sh\\file\\sub", 0);
    there("sh\\file\\sub");
    end();
    operate("copy below file into", 2, "sh\\one.txt|sh\\two.txt", "sh\\file\\sub", 0);
    end();
    operate("move below file", 1, "sh\\two.txt", "sh\\file\\sub", 0);
    there("sh\\two.txt");
    end();
}

static void flagged(void) {
    CreateDirectoryA("fl", NULL);
    CreateDirectoryA("fl\\tree", NULL);
    CreateDirectoryA("fl\\tree\\below", NULL);
    make("fl\\tree\\top");
    make("fl\\tree\\below\\deep");
    make("fl\\a");
    make("fl\\b");
    operate("copy no recursion", 2, "fl\\tree", "fl\\flat", 0x1000);
    there("fl\\flat");
    there("fl\\flat\\top");
    there("fl\\flat\\below");
    there("fl\\flat\\below\\deep");
    end();
    operate("copy wild no recursion", 2, "fl\\tree\\*", "fl\\wild", 0x1000);
    there("fl\\wild\\top");
    there("fl\\wild\\below");
    there("fl\\wild\\below\\deep");
    end();
    operate("copy no security", 2, "fl\\a", "fl\\sec", 0x800);
    there("fl\\sec");
    end();
    operate("copy no connected", 2, "fl\\a", "fl\\con", 0x2000);
    there("fl\\con");
    end();
    operate("copy no reparse", 2, "fl\\tree", "fl\\rep", 0x8000);
    there("fl\\rep\\below\\deep");
    end();
    operate("copy confirm mouse", 2, "fl\\a", "fl\\mouse", 2);
    there("fl\\mouse");
    end();
    operate("copy want nuke", 2, "fl\\a", "fl\\nuke", 0x4000);
    there("fl\\nuke");
    end();
    mapped("map plain", 2, "fl\\a", "fl\\m1", 0);
    end();
    mapped("map over", 2, "fl\\a", "fl\\b", 0);
    end();
    mapped("map collision", 2, "fl\\a", "fl\\b", 8);
    there("fl\\b - Copy");
    end();
    mapped("map collisions", 2, "fl\\a|fl\\b", "fl\\m2|fl\\m2", 9);
    there("fl\\m2");
    there("fl\\m2 - Copy");
    end();
    mapped("map tree", 2, "fl\\tree", "fl\\flat", 8);
    end();
    mapped("map move", 1, "fl\\m1", "fl\\b", 8);
    end();
    mapped("map missing", 2, "fl\\none", "fl\\x", 8);
    end();
    operate("delete no recursion", 3, "fl\\flat", NULL, 0x1000);
    there("fl\\flat");
    end();
    operate("delete wild no recursion", 3, "fl\\wild\\*", NULL, 0x1000);
    there("fl\\wild\\top");
    there("fl\\wild\\below");
    end();
    operate_exact("loud copy new", 2, "fl\\a", "fl\\loud", 0);
    there("fl\\loud");
    end();
    operate_exact("loud move new", 1, "fl\\loud", "fl\\loud2", 0x400);
    there("fl\\loud2");
    end();
    operate_exact("loud rename", 4, "fl\\loud2", "fl\\loud3", 4);
    there("fl\\loud3");
    end();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shfileop2: start\r\n");
    GetCurrentDirectoryA(sizeof here, here);
    CreateDirectoryA("sh", NULL);
    shapes();
    operate("clean shapes", 3, "sh", NULL, 0);
    there("sh");
    end();
    flagged();
    operate("clean flags", 3, "fl", NULL, 0);
    there("fl");
    put("\r\nshfileop2: end\r\n");
    ExitProcess(42);
}
