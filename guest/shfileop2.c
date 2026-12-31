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
    if (start > 0 && here[start - 1] != '\\') {
        start++;
    }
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
    operate("copy no connected", 2, "fl\\a", "fl\\conn", 0x2000);
    there("fl\\conn");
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

/* 一回目の答えで決まらなかった形: 行き先の無い呼び出しの行き先、ワイルドカードの行き先を調べる順、
 * 数の合わない並びの置き先、名前の対応表に入るもの。 */
static void here_or_beside(const char *stem) {
    there(stem);
    put(" |");
}

static void where(const char *directory) {
    static const char *const names[] = {"", "\\one", "\\two", "\\three", "\\one\\one", "\\two\\two"};
    char path[100];
    DWORD i;
    DWORD j;
    for (i = 0; i < COUNT(names); i++) {
        DWORD at = 0;
        for (j = 0; directory[j] != 0; j++) {
            path[at++] = directory[j];
        }
        for (j = 0; names[i][j] != 0; j++) {
            path[at++] = names[i][j];
        }
        path[at] = 0;
        there(path);
    }
}

static void nothing(void) {
    CreateDirectoryA("nt", NULL);
    CreateDirectoryA("nt\\ntdir", NULL);
    make("nt\\ntfile");
    make("nt\\ntdir\\in");
    make("rootfile");
    operate("null to renaming", 2, "nt\\ntfile", NULL, 8);
    here_or_beside("nt\\ntfile - Copy");
    there("ntfile");
    there("ntfile - Copy");
    end();
    operate("null to from here", 2, "rootfile", NULL, 0);
    end();
    operate("null to dir", 2, "nt\\ntdir", NULL, 0);
    there("ntdir");
    end();
    operate("null to missing", 2, "nt\\none", NULL, 0);
    end();
    operate("empty to dir", 2, "nt\\ntdir", "", 0);
    there("ntdir");
    there("ntdir\\in");
    end();
    operate("empty to again", 2, "nt\\ntfile", "", 0);
    there("ntfile");
    end();
    operate("empty to missing", 2, "nt\\none", "", 0);
    end();
    operate("empty to rename", 4, "nt\\ntfile", "", 0);
    there("nt\\ntfile");
    end();
    operate("empty to rename here", 4, "rootfile", "", 0);
    there("rootfile");
    end();
    operate("null to rename here", 4, "rootfile", NULL, 0);
    there("rootfile");
    end();
    operate("empty to move", 1, "nt\\ntfile", "", 8);
    there("nt\\ntfile");
    there("ntfile");
    there("ntfile - Copy");
    end();
    operate("empty from empty to", 2, "", "", 0);
    end();
    operate("delete here", 3, "rootfile|ntfile|ntfile - Copy|one.txt", NULL, 0);
    end();
    operate("clean dir", 3, "ntdir", NULL, 0);
    end();
}

static void wilds(void) {
    CreateDirectoryA("wd", NULL);
    make("wd\\one");
    make("wd\\two");
    operate("wild to missing", 2, "wd\\none", "wd\\a\\*", 0);
    there("wd\\a");
    end();
    operate("wild to move", 1, "wd\\one", "wd\\b\\*", 0);
    there("wd\\b");
    there("wd\\one");
    end();
    operate("wild in middle", 2, "wd\\one", "wd\\q*\\name", 0);
    there("wd\\q");
    end();
    operate("wild to two", 2, "wd\\one|wd\\two", "wd\\c\\*", 0);
    there("wd\\c");
    end();
    operate("wild to pairs", 2, "wd\\one|wd\\two", "wd\\p1|wd\\*", 1);
    there("wd\\p1");
    end();
    operate("wild to rename missing", 4, "wd\\none", "wd\\*", 0);
    end();
    operate("wild to rename many", 4, "wd\\one|wd\\two", "wd\\*", 0);
    end();
    operate("wild source rename none", 4, "wd\\zz*", "wd\\z", 0);
    end();
    operate("wild to same", 2, "wd\\one", "wd\\*", 0);
    end();
    operate("clean wild", 3, "wd", NULL, 0);
    end();
}

static void uneven(const char *name, DWORD function, const char *from, const char *to, DWORD flags) {
    CreateDirectoryA("un", NULL);
    make("un\\one");
    make("un\\two");
    make("un\\three");
    operate(name, function, from, to, flags);
    where("un\\x");
    where("un\\y");
    where("un\\z");
    there("un\\one");
    there("un\\two");
    there("un\\three");
    end();
    operate("clean uneven", 3, "un", NULL, 0);
    end();
}

static void counts(void) {
    uneven("two three", 2, "un\\one|un\\two", "un\\x|un\\y|un\\z", 1);
    uneven("three two", 2, "un\\one|un\\two|un\\three", "un\\x|un\\y", 1);
    uneven("two without multi", 2, "un\\one|un\\two", "un\\x|un\\y", 0);
    uneven("three two move", 1, "un\\one|un\\two|un\\three", "un\\x|un\\y", 1);
    uneven("one two move", 1, "un\\one", "un\\x|un\\y", 1);
    uneven("wild two", 2, "un\\t*", "un\\x|un\\y", 1);
    uneven("wild and name", 2, "un\\t*|un\\one", "un\\x|un\\y", 1);
    uneven("three two existing", 2, "un\\one|un\\two|un\\three", "un\\one|un\\two", 1);
}

static void below(void) {
    CreateDirectoryA("bf", NULL);
    CreateDirectoryA("bf\\dir", NULL);
    make("bf\\dir\\in");
    make("bf\\file");
    make("bf\\one");
    operate("below trailing", 2, "bf\\one", "bf\\file\\sub\\", 0);
    end();
    operate("below dir", 2, "bf\\dir", "bf\\file\\sub", 0);
    end();
    operate("below deep", 2, "bf\\one", "bf\\file\\sub\\deeper", 0);
    end();
    operate("below missing source", 2, "bf\\none", "bf\\file\\sub", 0);
    end();
    operate("below rename", 4, "bf\\one", "bf\\file\\sub", 0);
    end();
    operate("below dir move", 1, "bf\\dir", "bf\\file\\sub", 0);
    end();
    operate("clean below", 3, "bf", NULL, 0);
    end();
}

static void tables(void) {
    CreateDirectoryA("mp", NULL);
    CreateDirectoryA("mp\\d", NULL);
    CreateDirectoryA("mp\\into", NULL);
    CreateDirectoryA("mp\\into\\d", NULL);
    make("mp\\d\\in");
    make("mp\\into\\d\\in");
    make("mp\\f");
    mapped("map same dir", 2, "mp\\d", "mp", 8);
    there("mp\\d - Copy\\in");
    end();
    mapped("map dir onto dir", 2, "mp\\d", "mp\\into", 8);
    there("mp\\into\\d - Copy");
    there("mp\\into\\d\\in - Copy");
    end();
    mapped("map two", 2, "mp\\f|mp\\f", "mp|mp", 9);
    end();
    mapped("map then missing", 2, "mp\\f|mp\\none", "mp", 8);
    end();
    mapped("map rename", 4, "mp\\f", "mp\\d", 8);
    there("mp\\d (2)");
    there("mp\\d - Copy (2)");
    end();
    operate("clean map", 3, "mp", NULL, 0);
    end();
}

/* 二回目の答えで分かれ目が残った形: 同じ場所へのディレクトリ、当たりが一つのワイルドカードと組、名前を変える
 * ときの衝突の名前、同じ行き先の組、区切りで終わる行き先の途中が無いとき。 */
static void same_place(void) {
    CreateDirectoryA("sp", NULL);
    CreateDirectoryA("sp\\dir", NULL);
    CreateDirectoryA("sp\\two", NULL);
    make("sp\\dir\\in");
    make("sp\\file");
    operate("dir into own parent", 2, "sp\\dir", "sp", 0);
    end();
    operate("dir move into own parent", 1, "sp\\dir", "sp", 0);
    there("sp\\dir\\in");
    end();
    operate("dir move null", 1, "sp\\dir", NULL, 0);
    there("sp\\dir\\in");
    end();
    operate("dir move onto itself", 1, "sp\\dir", "sp\\dir", 0);
    there("sp\\dir\\in");
    there("sp\\dir\\dir");
    end();
    operate("dir null renaming", 2, "sp\\dir", NULL, 8);
    there("sp\\dir - Copy\\in");
    end();
    operate("file move null renaming", 1, "sp\\file", NULL, 8);
    there("sp\\file");
    there("sp\\file - Copy");
    end();
    operate("file move renaming onto itself", 1, "sp\\file", "sp\\file", 8);
    there("sp\\file - Copy");
    end();
    operate("null several", 2, "sp\\file|sp\\two", NULL, 0);
    end();
    operate("trailing missing parent", 2, "sp\\file", "sp\\no\\t\\", 0);
    there("sp\\no");
    there("sp\\no\\t");
    end();
    operate("clean same", 3, "sp", NULL, 0);
    end();
}

/* `directory` の下の全ての名前を、下へ下りながら書く。 */
typedef struct {
    DWORD attributes;
    DWORD times_and_size[10];
    char name[260];
    char alternate[14];
} FOUND;

IMPORT HANDLE WINAPI FindFirstFileA(LPCSTR pattern, FOUND *found);
IMPORT BOOL WINAPI FindNextFileA(HANDLE search, FOUND *found);
IMPORT BOOL WINAPI FindClose(HANDLE search);

static void tree(const char *directory) {
    FOUND found;
    char path[260];
    DWORD at = 0;
    DWORD i;
    HANDLE search;
    for (i = 0; directory[i] != 0; i++) {
        path[at++] = directory[i];
    }
    path[at++] = '\\';
    path[at] = '*';
    path[at + 1] = 0;
    search = FindFirstFileA(path, &found);
    if (search == INVALID_HANDLE_VALUE) {
        return;
    }
    do {
        if (found.name[0] == '.') {
            continue;
        }
        for (i = 0; found.name[i] != 0; i++) {
            path[at + i] = found.name[i];
        }
        path[at + i] = 0;
        there(path);
        if (found.attributes & 0x10) {
            tree(path);
        }
    } while (FindNextFileA(search, &found));
    FindClose(search);
}

static void leftover(const char *name, const char *from, const char *to) {
    CreateDirectoryA("lo", NULL);
    make("lo\\lo1");
    make("lo\\lo2");
    make("lo\\lo3");
    make("lo\\lo4");
    mapped(name, 1, from, to, 1);
    tree("lo");
    there("lo1");
    there("lo3");
    there("lo4");
    end();
    operate("clean leftover", 3, "lo", NULL, 0);
    end();
}

/* 同じ名前への衝突が一回の呼び出しで続くときの番号。`present` は呼ぶ前に作るファイル。 */
static void numbers(const char *name, const char *from, const char *to, const char *present) {
    CreateDirectoryA("nb", NULL);
    CreateDirectoryA("nb\\s1", NULL);
    CreateDirectoryA("nb\\s2", NULL);
    CreateDirectoryA("nb\\s3", NULL);
    CreateDirectoryA("nb\\d", NULL);
    make("nb\\a");
    make("nb\\b");
    make("nb\\c");
    make("nb\\s1\\f");
    make("nb\\s2\\f");
    make("nb\\s3\\f");
    if (present[0] != 0) {
        make(present);
    }
    mapped(name, 2, from, to, 9);
    tree("nb");
    end();
    operate("clean numbers", 3, "nb", NULL, 0);
    end();
}

static void numbering(void) {
    numbers("number three k", "nb\\a|nb\\b|nb\\c", "nb\\k|nb\\k|nb\\k", "");
    numbers("number present", "nb\\a|nb\\b", "nb\\k|nb\\k", "nb\\k");
    numbers("number both", "nb\\a|nb\\b", "nb\\k|nb\\k", "nb\\k - Copy");
    numbers("number other", "nb\\a|nb\\b", "nb\\p|nb\\k", "nb\\k");
    numbers("number two targets", "nb\\a|nb\\b", "nb\\k|nb\\c", "nb\\k");
    numbers("number into self", "nb\\a|nb\\s1", "nb\\k|nb\\s1\\sub", "nb\\k");
    numbers("number self first", "nb\\s1|nb\\a", "nb\\s1\\sub|nb\\k", "nb\\k");
}

/* ディレクトリを自分の中へ写すか移す形の、旗ごとの答え。 */
static void inside(const char *name, DWORD function, DWORD flags) {
    CreateDirectoryA("is", NULL);
    CreateDirectoryA("is\\s", NULL);
    make("is\\s\\f");
    operate(name, function, "is\\s", "is\\s\\sub", flags);
    tree("is");
    end();
    operate("clean inside", 3, "is", NULL, 0);
    end();
}

static void paired(void) {
    leftover("leftover three two", "lo\\lo1|lo\\lo2|lo\\lo3", "lo\\x|lo\\y");
    leftover("leftover four two", "lo\\lo1|lo\\lo2|lo\\lo3|lo\\lo4", "lo\\x|lo\\y");
    leftover("leftover two three", "lo\\lo1|lo\\lo2", "lo\\x|lo\\y|lo\\z");
    uneven("one wild and name", 2, "un\\tw*|un\\one", "un\\x|un\\y", 1);
    uneven("name and one wild", 2, "un\\one|un\\tw*", "un\\x|un\\y", 1);
    uneven("name then wild target", 2, "un\\one|un\\two", "un\\x|un\\*", 1);
    uneven("wild target then name", 2, "un\\one|un\\two", "un\\*|un\\y", 1);
    uneven("pairs one missing", 2, "un\\one|un\\none", "un\\x|un\\y", 1);
}

static void renamed(void) {
    CreateDirectoryA("rn", NULL);
    make("rn\\a.txt");
    make("rn\\b.txt");
    make("rn\\c.txt");
    make("rn\\d.txt");
    mapped("rename collision", 4, "rn\\a.txt", "rn\\b.txt", 8);
    there("rn\\a.txt");
    there("rn\\b (2).txt");
    end();
    mapped("rename collision again", 4, "rn\\c.txt", "rn\\b.txt", 8);
    there("rn\\b (3).txt");
    end();
    mapped("rename to itself", 4, "rn\\d.txt", "rn\\d.txt", 8);
    there("rn\\d.txt");
    there("rn\\d (2).txt");
    end();
    operate("rename one to two", 4, "rn\\b.txt", "rn\\x|rn\\y", 1);
    there("rn\\x");
    there("rn\\b.txt");
    end();
    operate("rename two to one", 4, "rn\\b.txt|rn\\none", "rn\\x", 0);
    there("rn\\x");
    end();
    operate("rename missing below file", 4, "rn\\none", "rn\\b.txt\\sub", 0);
    end();
    make("rn\\a");
    make("rn\\b");
    make("rn\\k");
    make("rn\\g");
    mapped("map same target", 2, "rn\\a|rn\\b", "rn\\k|rn\\k", 9);
    end();
    mapped("map three same", 2, "rn\\a|rn\\a|rn\\a", "rn\\g|rn\\g|rn\\g", 9);
    end();
    CreateDirectoryA("rn\\dd", NULL);
    mapped("map two onto dir", 2, "rn\\a|rn\\b", "rn\\dd|rn\\dd", 9);
    end();
    CreateDirectoryA("rn\\self", NULL);
    mapped("map then into itself", 2, "rn\\a|rn\\self", "rn\\k|rn\\self\\sub", 9);
    end();
    operate("clean renamed", 3, "rn", NULL, 0);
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
    end();
    nothing();
    operate("clean nothing", 3, "nt", NULL, 0);
    end();
    wilds();
    counts();
    below();
    tables();
    same_place();
    paired();
    renamed();
    numbering();
    inside("inside renaming", 2, 8);
    inside("inside many", 2, 1);
    inside("inside move renaming", 1, 8);
    inside("inside move many", 1, 1);
    put("\r\nshfileop2: end\r\n");
    ExitProcess(42);
}
