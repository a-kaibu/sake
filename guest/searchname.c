/*
 * 名前を探す縦断シナリオ (kernel32 の SearchPathA/W・NeedCurrentDirectoryForExePathA/W)。体験版 9ecf (吉里吉里2) は、DirectSound の装置の
 * 駆動部の名前を SearchPathA で探し、ファイルの版を調べる。
 *
 * 作業用のディレクトリ sp.dir を作って現在のディレクトリにし、その下にファイルとディレクトリを置く。現在のディレクトリの名前は
 * 実行する場所で変わるので、答えの始まりがそれなら <here> と書き、長さはその分を引いて書く。
 *
 * - 置き場所を渡す (一つ・二つ・無いもの・空) と渡さない、拡張子 (NULL・.tmp・点の無いもの、名前に拡張子があるとき)、
 *   ディレクトリ、道筋のある名前、完全な名前、入れ物の大きさ、最後の部分の指す所。
 * - 現在のディレクトリを探すか。環境変数で探さないと決めたとき。
 *
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI SearchPathA(LPCSTR places, LPCSTR name, LPCSTR extension, DWORD size, char *out, char **part);
IMPORT DWORD WINAPI SearchPathW(const WCHAR *places, const WCHAR *name, const WCHAR *extension, DWORD size, WCHAR *out, WCHAR **part);
IMPORT BOOL WINAPI NeedCurrentDirectoryForExePathA(LPCSTR name);
IMPORT BOOL WINAPI NeedCurrentDirectoryForExePathW(const WCHAR *name);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *out);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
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

static void make(LPCSTR name) {
    CloseHandle(CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL));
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
    put("searchname: start\r\n");
    CreateDirectoryA("sp.dir", NULL);
    SetCurrentDirectoryA("sp.dir");
    here_length = GetCurrentDirectoryA(sizeof here, here);
    make("ab.tmp");
    CreateDirectoryA("Long Directory", NULL);
    make("Long Directory\\inner file.text");
    searches();
    executables();
    /* 現在のディレクトリを探さないと決めた環境 (値は問わないかも見る)。 */
    SetEnvironmentVariableA("NoDefaultCurrentDirectoryInExePath", "1");
    executables();
    SetEnvironmentVariableA("NoDefaultCurrentDirectoryInExePath", "0");
    executables();
    SetEnvironmentVariableA("NoDefaultCurrentDirectoryInExePath", NULL);
    DeleteFileA("Long Directory\\inner file.text");
    RemoveDirectoryA("Long Directory");
    DeleteFileA("ab.tmp");
    SetCurrentDirectoryA("..");
    RemoveDirectoryA("sp.dir");
    put("searchname: end\r\n");
    ExitProcess(42);
}
