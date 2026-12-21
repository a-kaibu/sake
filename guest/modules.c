/*
 * モジュールと起動の情報の縦断シナリオ (kernel32 の GetModuleHandleA・GetModuleHandleW・
 * SetUnhandledExceptionFilter・GetStartupInfoA):
 *
 * - GetModuleHandleA/W: NULL は実行ファイル。実行ファイルのファイルの名前は大文字と小文字を区別せずに
 *   見つかり、拡張子を外した名前 (".dll" を足す) と終わりの "." の名前は見つからない。読み込んで
 *   いない DLL は NULL と ERROR_MOD_NOT_FOUND。成功は最後のエラーを変えない。
 * - SetUnhandledExceptionFilter は前に置いた関数を返す (初めは NULL)。
 * - GetStartupInfoA の大きさ、予約の欄、標準のハンドル。
 *
 * C のランタイムを使わない (msvcrt.dll を読み込まない)。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT HANDLE WINAPI GetModuleHandleW(const unsigned short *name);
typedef long(WINAPI *Filter)(void *pointers);
IMPORT Filter WINAPI SetUnhandledExceptionFilter(Filter filter);
typedef struct {
    DWORD cb;
    char *reserved;
    char *desktop;
    char *title;
    DWORD x, y, x_size, y_size, x_chars, y_chars, fill;
    DWORD flags;
    unsigned short show;
    unsigned short reserved2_size;
    void *reserved2;
    HANDLE input;
    HANDLE output;
    HANDLE error;
} StartupInfo;
IMPORT void WINAPI GetStartupInfoA(StartupInfo *info);
typedef struct {
    DWORD cb;
    unsigned short *reserved;
    unsigned short *desktop;
    unsigned short *title;
    DWORD x, y, x_size, y_size, x_chars, y_chars, fill;
    DWORD flags;
    unsigned short show;
    unsigned short reserved2_size;
    void *reserved2;
    HANDLE input;
    HANDLE output;
    HANDLE error;
} StartupInfoW;
IMPORT void WINAPI GetStartupInfoW(StartupInfoW *info);

static long WINAPI first_filter(void *pointers) {
    (void)pointers;
    return 0;
}

static long WINAPI second_filter(void *pointers) {
    (void)pointers;
    return 1;
}

/* 名前で探した結果が base と同じか (0 なら見つからなかった) と、最後のエラー。 */
static void found_line(const char *name, HANDLE got, HANDLE base) {
    put(name);
    put(got == NULL ? "=null" : got == base ? "=same" : "=other");
    line(" error", GetLastError());
}

static void ascii(const char *name, const char *text, HANDLE base) {
    HANDLE got;
    SetLastError(1234);
    got = GetModuleHandleA(text);
    found_line(name, got, base);
}

static void wide(const char *name, const char *text, HANDLE base) {
    unsigned short buffer[300];
    HANDLE got;
    int i;
    for (i = 0; text[i] != 0; i++) {
        buffer[i] = (unsigned char)text[i];
    }
    buffer[i] = 0;
    SetLastError(1234);
    got = GetModuleHandleW(buffer);
    found_line(name, got, base);
}

static void modules(void) {
    char path[300];
    char *file;
    char upper[300];
    char bare[300];
    char dotted[300];
    HANDLE exe = GetModuleHandleA(NULL);
    int i;
    line("module.null_wide", (DWORD)(GetModuleHandleW(NULL) == exe));
    GetModuleFileNameA(NULL, path, sizeof(path));
    file = path;
    for (i = 0; path[i] != 0; i++) {
        if (path[i] == '\\') {
            file = path + i + 1;
        }
    }
    for (i = 0; file[i] != 0; i++) {
        upper[i] = file[i] >= 'a' && file[i] <= 'z' ? (char)(file[i] - 32) : file[i];
        bare[i] = file[i];
        dotted[i] = file[i];
    }
    upper[i] = 0;
    bare[i] = 0;
    dotted[i] = 0;
    for (i = 0; bare[i] != 0; i++) {
        if (bare[i] == '.') {
            bare[i] = 0;
            dotted[i + 1] = 0;
            break;
        }
    }
    ascii("module.exe", file, exe);
    ascii("module.exe_upper", upper, exe);
    ascii("module.exe_bare", bare, exe);
    ascii("module.exe_dot", dotted, exe);
    ascii("module.missing", "sake_missing.dll", exe);
    ascii("module.missing_bare", "SAKE_MISSING", exe);
    ascii("module.missing_dot", "sake_missing.", exe);
    wide("module.wide_exe", file, exe);
    wide("module.wide_upper", upper, exe);
    wide("module.wide_missing", "sake_missing.dll", exe);
}

static void filters(void) {
    line("filter.first", (DWORD)(SetUnhandledExceptionFilter(first_filter) == NULL));
    line("filter.second", (DWORD)(SetUnhandledExceptionFilter(second_filter) == first_filter));
    line("filter.cleared", (DWORD)(SetUnhandledExceptionFilter(NULL) == second_filter));
    line("filter.empty", (DWORD)(SetUnhandledExceptionFilter(NULL) == NULL));
}

static void startup(void) {
    StartupInfo info;
    DWORD *words = (DWORD *)&info;
    int i;
    for (i = 0; i < (int)(sizeof(info) / sizeof(DWORD)); i++) {
        words[i] = 0xCCCCCCCCu;
    }
    SetLastError(1234);
    GetStartupInfoA(&info);
    line("startup.error", GetLastError());
    /* lpReserved と cbReserved2・lpReserved2 は起動したプロセスが決める (CI の bash は C のランタイムの
     * ファイルの表を渡す) ので書かない。sake は何も渡さない起動と同じく NULL と 0 を置く。 */
    line("startup.cb", info.cb);
    line("startup.desktop", (DWORD)(info.desktop != NULL));
    line("startup.title", (DWORD)(info.title != NULL));
    line("startup.std_handles", info.flags & 0x100u);
    line("startup.output", (DWORD)(info.output == GetStdHandle(STD_OUTPUT_HANDLE)));
}

/* 0 で終わる UTF-16 の文字列が、0 で終わる 1 バイトの文字列 (ASCII) を 1 文字ずつ広げたものと同じか。 */
static DWORD widened(const unsigned short *wide, const char *narrow) {
    int i;
    if (wide == NULL || narrow == NULL) {
        return 0;
    }
    for (i = 0; narrow[i] != 0; i++) {
        if (wide[i] != (unsigned char)narrow[i]) {
            return 0;
        }
    }
    return wide[i] == 0;
}

/* GetStartupInfoW: 欄は A 版と同じ形で、デスクトップの名前と題は A 版の文字列を広げた UTF-16 (別の場所)。 */
static void startup_wide(void) {
    StartupInfo narrow;
    StartupInfoW info;
    DWORD *words = (DWORD *)&info;
    int i;
    for (i = 0; i < (int)(sizeof(info) / sizeof(DWORD)); i++) {
        words[i] = 0xCCCCCCCCu;
    }
    GetStartupInfoA(&narrow);
    SetLastError(1234);
    GetStartupInfoW(&info);
    line("startupw.error", GetLastError());
    line("startupw.cb", info.cb);
    line("startupw.desktop_widened", widened(info.desktop, narrow.desktop));
    line("startupw.title_widened", widened(info.title, narrow.title));
    line("startupw.desktop_apart", (DWORD)((void *)info.desktop != (void *)narrow.desktop));
    line("startupw.std_handles", info.flags & 0x100u);
    line("startupw.output", (DWORD)(info.output == GetStdHandle(STD_OUTPUT_HANDLE)));
    line("startupw.layout", (DWORD)(info.x == narrow.x && info.y == narrow.y && info.x_size == narrow.x_size && info.y_size == narrow.y_size && info.x_chars == narrow.x_chars && info.y_chars == narrow.y_chars && info.fill == narrow.fill && info.flags == narrow.flags && info.show == narrow.show && info.input == narrow.input && info.error == narrow.error));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("modules: start\r\n");
    modules();
    filters();
    startup();
    startup_wide();
    put("modules: done\r\n");
    ExitProcess(42);
}
