/*
 * 道筋の長い名前と短い名前、名前を探す縦断シナリオ (kernel32 の GetLongPathNameA/W・GetShortPathNameA/W・SearchPathA/W・
 * GetTempFileNameW・NeedCurrentDirectoryForExePathA/W)。
 *
 * 作業用のディレクトリ sp.dir を作って現在のディレクトリにし、その下に短い名前と長い名前のファイルとディレクトリを置く。現在の
 * ディレクトリの名前は実行する場所で変わるので、答えの始まりがそれなら <here> と書き、長さはその分を引いて書く。
 *
 * - 長い名前・短い名前: 相対・完全な名前、大文字と小文字の違い、区切りの重なりと / と . と ..、終わりの区切り、無い名前、空、NULL、
 *   入れ物の大きさ (0・1・ちょうど・一つ足りない)、入力と同じ入れ物。
 * - 探す: 置き場所を渡す (一つ・二つ・無いもの・空) と渡さない、拡張子 (NULL・.tmp・点の無いもの、名前に拡張子があるとき)、
 *   ディレクトリ、道筋のある名前、完全な名前、入れ物の大きさ、最後の部分の指す所。
 *
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned int UINT;

IMPORT DWORD WINAPI GetLongPathNameA(LPCSTR name, char *out, DWORD size);
IMPORT DWORD WINAPI GetLongPathNameW(const WCHAR *name, WCHAR *out, DWORD size);
IMPORT DWORD WINAPI GetShortPathNameA(LPCSTR name, char *out, DWORD size);
IMPORT DWORD WINAPI GetShortPathNameW(const WCHAR *name, WCHAR *out, DWORD size);
IMPORT DWORD WINAPI SearchPathA(LPCSTR places, LPCSTR name, LPCSTR extension, DWORD size, char *out, char **part);
IMPORT DWORD WINAPI SearchPathW(const WCHAR *places, const WCHAR *name, const WCHAR *extension, DWORD size, WCHAR *out, WCHAR **part);
IMPORT UINT WINAPI GetTempFileNameW(const WCHAR *directory, const WCHAR *prefix, UINT unique, WCHAR *out);
IMPORT BOOL WINAPI NeedCurrentDirectoryForExePathA(LPCSTR name);
IMPORT BOOL WINAPI NeedCurrentDirectoryForExePathW(const WCHAR *name);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *out);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI SetEnvironmentVariableA(LPCSTR name, LPCSTR value);

#define MARK 1234u
#define ROOM 600u

static char here[300];
static DWORD here_length;
static char text_a[ROOM];
static char other_a[ROOM];
static WCHAR text_w[ROOM];
static WCHAR wide_one[ROOM];
static WCHAR wide_two[ROOM];
static WCHAR wide_three[ROOM];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static const WCHAR *widened(WCHAR *room, LPCSTR text) {
    DWORD i;
    if (text == NULL) {
        return NULL;
    }
    for (i = 0; i == 0 || text[i - 1] != 0; i++) {
        room[i] = (unsigned char)text[i];
    }
    return room;
}

/* W 版の答えを A の文字にして、同じ書き方で書く。 */
static void narrowed(void) {
    DWORD i;
    for (i = 0; i < ROOM; i++) {
        text_a[i] = (char)text_w[i];
    }
}

static BOOL starts_here(const char *text) {
    DWORD i;
    for (i = 0; i < here_length; i++) {
        char left = text[i];
        char right = here[i];
        left = left >= 'a' && left <= 'z' ? (char)(left - 32) : left;
        right = right >= 'a' && right <= 'z' ? (char)(right - 32) : right;
        if (left != right) {
            return FALSE;
        }
    }
    return TRUE;
}

static void put_path(const char *text) {
    if (here_length != 0 && starts_here(text)) {
        put("<here>");
        text += here_length;
    }
    put(text);
}

static void fill(void) {
    DWORD i;
    for (i = 0; i < ROOM; i++) {
        text_a[i] = '~';
        text_w[i] = '~';
    }
    text_a[ROOM - 1] = 0;
    text_w[ROOM - 1] = 0;
}

/* 書かれたか (`~` のままか) と、書かれた文字。 */
static void show(DWORD result, DWORD error) {
    BOOL full = result != 0 && text_a[0] != '~' && starts_here(text_a);
    put_value(" result", full ? result - here_length : result);
    put_value(" error", error);
    if (text_a[0] == '~') {
        put(" untouched");
    } else {
        put(" text=");
        put_path(text_a);
    }
}

typedef enum { LONG_NAME, SHORT_NAME } KIND;

static void ask(KIND kind, LPCSTR name, DWORD size) {
    DWORD result;
    DWORD error;
    const WCHAR *wide = widened(wide_one, name);
    put(kind == LONG_NAME ? "long [" : "short [");
    if (name == NULL) {
        put("NULL");
    } else {
        put_path(name);
    }
    put("]");
    put_value(" size", size);
    fill();
    SetLastError(MARK);
    result = kind == LONG_NAME ? GetLongPathNameA(name, text_a, size) : GetShortPathNameA(name, text_a, size);
    error = GetLastError();
    put(" a:");
    show(result, error);
    fill();
    SetLastError(MARK);
    result = kind == LONG_NAME ? GetLongPathNameW(wide, text_w, size) : GetShortPathNameW(wide, text_w, size);
    error = GetLastError();
    narrowed();
    put(" w:");
    show(result, error);
    put("\r\n");
}

static void full(char *out, LPCSTR tail) {
    DWORD i;
    DWORD j;
    for (i = 0; i < here_length; i++) {
        out[i] = here[i];
    }
    for (j = 0; j == 0 || tail[j - 1] != 0; j++) {
        out[i + j] = tail[j];
    }
}

static void names(void) {
    static const char *const NAMES[] = {
        "ab.tmp", "AB.TMP", "Mixed Case Name.text", "mixed case name.TEXT", "Long Directory", "long directory\\inner file.text", "LONG DIRECTORY\\", "Long Directory\\\\inner file.text",
        "Long Directory/inner file.text", ".\\ab.tmp", "Long Directory\\..\\ab.tmp", ".", "..\\sp.dir", "missing.tmp", "missing.dir\\ab.tmp", "", "a|b", "ab.tmp\\", "\\", "C:\\", "c:\\windows\\SYSTEM32",
        "C:\\WINDOWS", "Q:\\x", NULL,
    };
    static const DWORD SIZES[] = {0, 1, 6, 7, 8};
    DWORD i;
    DWORD kind;
    for (kind = 0; kind < 2; kind++) {
        for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
            ask((KIND)kind, NAMES[i], ROOM - 1);
        }
        full(other_a, "\\MIXED case NAME.text");
        ask((KIND)kind, other_a, ROOM - 1);
        for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
            ask((KIND)kind, "AB.TMP", SIZES[i]);
        }
        fill();
        full(text_a, "\\long directory");
        SetLastError(MARK);
        i = kind == 0 ? GetLongPathNameA(text_a, text_a, ROOM) : GetShortPathNameA(text_a, text_a, ROOM);
        put("same_buffer");
        show(i, GetLastError());
        SetLastError(MARK);
        i = kind == 0 ? GetLongPathNameA("ab.tmp", NULL, 0) : GetShortPathNameA("ab.tmp", NULL, 0);
        put_value(" null", i);
        put_value(" error", GetLastError());
        put("\r\n");
    }
}

static void make(LPCSTR name) {
    CloseHandle(CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL));
}

/* 8.3 の形かどうかの境目: 名前の大文字と小文字を変えて尋ね、本当の綴りに直るかを見る。 */
static void shapes(void) {
    static const char *const NAMES[] = {
        "Abcdefgh.Txt", "Abcdefghi.Txt", "Abcdefgh.Text", "Abc", "Abc.D", "A.b.c", "Ab c.Txt", "Ab+c.Txt", "Ab,c.Txt", "Ab;c.Txt", "Ab=c.Txt", "Ab[c.Txt", "Ab]c.Txt", "Ab~c.Txt", "Ab~1.Txt", "Ab-c.Txt",
        "Ab_c.Txt", "Ab!c.Txt", "Ab#c.Txt", "Ab$c.Txt", "Ab%c.Txt", "Ab&c.Txt", "Ab'c.Txt", "Ab(c).Txt", "Ab@c.Txt", "Ab^c.Txt", "Ab`c.Txt", "Ab{c}.Txt", ".Abc", ".Abcdefghij", "Abcdefgh1", "Ab.T+t",
        "Ab.T t", "Ab~.Txt", "Abcdef~1.Txt", "Abcdefg~1.Txt", "Ab\xE9.Txt", "\xC9.Txt",
    };
    char lower[32];
    char nested[64];
    DWORD i;
    DWORD k;
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        make(NAMES[i]);
        for (k = 0; k == 0 || NAMES[i][k - 1] != 0; k++) {
            lower[k] = NAMES[i][k] >= 'A' && NAMES[i][k] <= 'Z' ? (char)(NAMES[i][k] + 32) : NAMES[i][k];
        }
        ask(LONG_NAME, lower, ROOM - 1);
        ask(SHORT_NAME, lower, ROOM - 1);
        for (k = 0; k == 0 || NAMES[i][k - 1] != 0; k++) {
            nested[k] = NAMES[i][k];
        }
        DeleteFileA(NAMES[i]);
        /* 途中の部分でも同じか。 */
        if (i < 8) {
            DWORD at = k - 1;
            static const char TAIL[] = "\\In.Txt";
            CreateDirectoryA(NAMES[i], NULL);
            for (k = 0; k < sizeof TAIL; k++) {
                nested[at + k] = TAIL[k];
            }
            make(nested);
            for (k = 0; nested[k] != 0; k++) {
                nested[k] = nested[k] >= 'A' && nested[k] <= 'Z' ? (char)(nested[k] + 32) : nested[k];
            }
            ask(LONG_NAME, nested, ROOM - 1);
            DeleteFileA(nested);
            RemoveDirectoryA(NAMES[i]);
        }
    }
}

static void search(LPCSTR places, LPCSTR name, LPCSTR extension, DWORD size) {
    char *part = (char *)0x55555555u;
    WCHAR *part_w = (WCHAR *)0x55555555u;
    DWORD result;
    DWORD error;
    put("search [");
    put_path(places == NULL ? "NULL" : places);
    put("] [");
    put_path(name == NULL ? "NULL" : name);
    put("] [");
    put(extension == NULL ? "NULL" : extension);
    put("]");
    put_value(" size", size);
    fill();
    SetLastError(MARK);
    result = SearchPathA(places, name, extension, size, text_a, &part);
    error = GetLastError();
    put(" a:");
    show(result, error);
    put(" part=");
    put_path(part == (char *)0x55555555u ? "kept" : part == NULL ? "null" : part >= text_a && part < text_a + ROOM ? part : "outside");
    fill();
    SetLastError(MARK);
    result = SearchPathW(widened(wide_one, places), widened(wide_two, name), widened(wide_three, extension), size, text_w, &part_w);
    error = GetLastError();
    narrowed();
    put(" w:");
    show(result, error);
    put(" part=");
    put_path(part_w == (WCHAR *)0x55555555u ? "kept" : part_w == NULL ? "null" : part_w >= text_w && part_w < text_w + ROOM ? text_a + (part_w - text_w) : "outside");
    put("\r\n");
}

static void searches(void) {
    static const DWORD SIZES[] = {0, 1, 5, 300};
    DWORD i;
    search(".", "ab.tmp", NULL, 599);
    search(here, "ab.tmp", NULL, 599);
    search(here, "AB.tmp", ".exe", 599);
    search(here, "ab", ".tmp", 599);
    search(here, "ab", "tmp", 599);
    search(here, "ab.", ".tmp", 599);
    search(here, "ab", NULL, 599);
    search(here, "Long Directory", NULL, 599);
    search("Long Directory", "inner file.text", NULL, 599);
    search("Long Directory\\", "inner file.text", NULL, 599);
    search("missing;Long Directory;.", "ab.tmp", NULL, 599);
    search(".;Long Directory", "inner file.text", NULL, 599);
    search(" Long Directory", "inner file.text", NULL, 599);
    search("\"Long Directory\"", "inner file.text", NULL, 599);
    search("", "ab.tmp", NULL, 599);
    search(";", "ab.tmp", NULL, 599);
    search("missing", "ab.tmp", NULL, 599);
    search("missing", "Long Directory\\inner file.text", NULL, 599);
    search("missing", ".\\ab.tmp", NULL, 599);
    search("Long Directory", "..\\ab.tmp", NULL, 599);
    full(other_a, "\\ab.tmp");
    search("missing", other_a, NULL, 599);
    full(other_a, "\\ab");
    search("missing", other_a, ".tmp", 599);
    search(NULL, "ab.tmp", NULL, 599);
    search(NULL, "missing.tmp", NULL, 599);
    search(NULL, "kernel32", ".dll", 599);
    search(NULL, "KERNEL32.DLL", NULL, 599);
    search(".", "", NULL, 599);
    search(".", NULL, NULL, 599);
    search(".", "a|b", NULL, 599);
    search(".", "ab.tmp ", NULL, 599);
    search("missing", "C:ab.tmp", NULL, 599);
    search("missing", ".ab", NULL, 599);
    search("missing", "..", NULL, 599);
    search("missing", ".", NULL, 599);
    search("missing", "/ab.tmp", NULL, 599);
    search("Long Directory", "./ab.tmp", NULL, 599);
    search(".", "ab.tmp.", NULL, 599);
    search(".", " ab.tmp", NULL, 599);
    search(".", "ab.tmp", "", 599);
    search(".", "ab", ".", 599);
    search(".", "ab", ".a|b", 599);
    search(".", "*.tmp", NULL, 599);
    search(". ;Long Directory", "ab.tmp", NULL, 599);
    search("a|b;.", "ab.tmp", NULL, 599);
    search("a|b", "ab.tmp", NULL, 599);
    search(".\\", "ab.tmp", NULL, 599);
    search("./", "ab.tmp", NULL, 599);
    search(".;", "missing.tmp", NULL, 599);
    search(";;Long Directory", "inner file.text", NULL, 599);
    search("missing", "missing.dir\\ab.tmp", NULL, 599);
    search("missing", "Long Directory\\", NULL, 599);
    search("missing", "Long Directory\\inner file", ".text", 599);
    search("missing", "Long.x\\inner file", ".text", 599);
    search("NUL", "ab.tmp", NULL, 599);
    search(".", "...", NULL, 599);
    search(".", "ab.tmp. .", NULL, 599);
    search("Long Directory\\...", "ab.tmp", NULL, 599);
    search("Long Directory.", "inner file.text", NULL, 599);
    search("Long Directory..", "inner file.text", NULL, 599);
    search("Long Directory ", "inner file.text", NULL, 599);
    search("Long Directory\\..", "ab.tmp", NULL, 599);
    search(".", "C:ab.tmp", NULL, 599);
    search(NULL, "C:ab.tmp", NULL, 599);
    search(NULL, "C:\\missing.tmp", NULL, 599);
    search(NULL, ".\\missing.tmp", NULL, 599);
    search(NULL, "\\missing.tmp", NULL, 599);
    search("C:\\Windows", "system32\\", NULL, 599);
    search("C:\\Windows", "system32\\...", NULL, 599);
    search("C:\\Windows", "system32\\. .", NULL, 599);
    search("C:\\Windows", "C:\\", NULL, 599);
    search("C:\\Windows", ". .", NULL, 599);
    search("C:\\Windows", " ", NULL, 599);
    search(".", "NUL", NULL, 599);
    search(".", "nul", ".txt", 599);
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        search("C:\\Windows", "system32", NULL, SIZES[i]);
    }
    for (i = 19; i <= 21; i++) {
        search("C:\\Windows", "system32", NULL, i);
    }
}

static void temporary(LPCSTR directory, LPCSTR prefix, UINT unique) {
    DWORD result;
    DWORD error;
    fill();
    SetLastError(MARK);
    result = GetTempFileNameW(widened(wide_one, directory), widened(wide_two, prefix), unique, text_w);
    error = GetLastError();
    narrowed();
    put("temporary [");
    put_path(directory);
    put("] [");
    put(prefix);
    put("]");
    put_value(" unique", unique);
    if ((unique & 0xFFFF) == 0) {
        put_value(" made", result != 0);
        put_value(" exists", GetFileAttributesA(text_a) != 0xFFFFFFFFu);
        DeleteFileA(text_a);
    } else {
        /* 答えは番号なので、名前の長さとして引かない。 */
        put_value(" number", result);
        put_value(" error", error);
        put(" text=");
        put_path(text_a[0] == '~' ? "~" : text_a);
    }
    put("\r\n");
}

static void executables(void) {
    static const char *const NAMES[] = {"ab.exe", ".\\ab.exe", "C:\\ab.exe", "x/y", "C:ab", ""};
    DWORD i;
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        put("need [");
        put(NAMES[i]);
        put("]");
        SetLastError(MARK);
        put_value(" a", (DWORD)NeedCurrentDirectoryForExePathA(NAMES[i]));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" w", (DWORD)NeedCurrentDirectoryForExePathW(widened(wide_one, NAMES[i])));
        put_value(" error", GetLastError());
        put("\r\n");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("searchpath: start\r\n");
    CreateDirectoryA("sp.dir", NULL);
    SetCurrentDirectoryA("sp.dir");
    here_length = GetCurrentDirectoryA(sizeof here, here);
    make("ab.tmp");
    make("Mixed Case Name.text");
    CreateDirectoryA("Long Directory", NULL);
    make("Long Directory\\inner file.text");
    names();
    shapes();
    searches();
    temporary(".", "pre", 0x1234);
    temporary(here, "prefix", 0x12345678u);
    temporary("Long Directory\\", "", 1);
    temporary("missing", "pre", 7);
    temporary(".", "pre", 0);
    temporary("missing", "pre", 0);
    temporary("ab.tmp", "pre", 9);
    temporary("ab.tmp", "pre", 0);
    temporary("a|b", "pre", 9);
    temporary("", "pre", 9);
    temporary(".\\\\", "a|b", 9);
    temporary(".", "a.b", 0xFFFF0000u);
    executables();
    /* 現在のディレクトリを探さないと決めた環境 (値は問わないかも見る)。 */
    SetEnvironmentVariableA("NoDefaultCurrentDirectoryInExePath", "1");
    executables();
    SetEnvironmentVariableA("NoDefaultCurrentDirectoryInExePath", "0");
    executables();
    SetEnvironmentVariableA("NoDefaultCurrentDirectoryInExePath", NULL);
    DeleteFileA("Long Directory\\inner file.text");
    RemoveDirectoryA("Long Directory");
    DeleteFileA("Mixed Case Name.text");
    DeleteFileA("ab.tmp");
    SetCurrentDirectoryA("..");
    RemoveDirectoryA("sp.dir");
    put("searchpath: end\r\n");
    ExitProcess(42);
}
