/*
 * 実行中にゲストの DLL を読み込み、放す縦断シナリオ (kernel32 の LoadLibraryExA・LoadLibraryExW・LoadLibraryA・
 * FreeLibrary・GetModuleHandleA・GetModuleFileNameA・GetProcAddress)。体験版 (Softpal) は、実行ファイルの下の
 * ディレクトリの dll\PAL.dll を完全な名前と LOAD_WITH_ALTERED_SEARCH_PATH で読み込む。PAL.dll は同じディレクトリの
 * 他の DLL を import する。
 *
 * 資源の DLL を実行ファイルと同じ所の plug ディレクトリへ書き出してから、次を確かめる:
 * - 旗 0 では、読み込む DLL のディレクトリを依存の DLL のために探さない (実行ファイルの所に無ければ読めない)。
 * - 旗 8 では探し、依存の先から初期化の関数を呼ぶ。最後のエラー、名前とパスの引き方、二度目の読み込み。
 * - 読み込む前からあるスレッドと後のスレッドの知らせ。
 * - 数の分だけ放すまで読み込んだままで、最後に放すと終わりの知らせの後で外れる。依存の DLL だけを別に読み込んだとき。
 * - 初期化の関数が FALSE を返した DLL、無いファイル、無いディレクトリ、イメージでないファイル、空のファイル。
 * - 読み込んだままプロセスを終える。
 *
 * 各行の前に最後のエラーを 1234 にする。アドレスは書かず、同じかどうかだけを書く。
 */
#include "out.h"

typedef const unsigned short *LPCWSTR;

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryW(LPCWSTR name);
IMPORT HANDLE WINAPI LoadLibraryExA(LPCSTR name, HANDLE file, DWORD flags);
IMPORT HANDLE WINAPI LoadLibraryExW(LPCWSTR name, HANDLE file, DWORD flags);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT HANDLE WINAPI FindResourceA(HANDLE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HANDLE module, HANDLE info);
IMPORT void *WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HANDLE module, HANDLE info);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);

#define MARK 1234u
#define ALTERED 0x8u
#define ID(n) ((LPCSTR)(DWORD)(n))

typedef DWORD (*PLUG)(void);

static char dir[300];
static DWORD dir_len;
static char full[400];
static unsigned short wide[400];

/* 実行ファイルのディレクトリの下の `tail` の完全な名前。 */
static const char *under(const char *tail) {
    DWORD i;
    for (i = 0; i < dir_len; i++) {
        full[i] = dir[i];
    }
    for (i = 0; tail[i] != 0; i++) {
        full[dir_len + i] = tail[i];
    }
    full[dir_len + i] = 0;
    return full;
}

static void result(const char *name, HANDLE got, DWORD error) {
    put(name);
    put(got != NULL ? " loaded" : " null");
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static HANDLE load_ex(const char *name, const char *tail, DWORD flags) {
    HANDLE got;
    DWORD error;
    put(name);
    put(":\r\n");
    under(tail);
    SetLastError(MARK);
    got = LoadLibraryExA(full, NULL, flags);
    error = GetLastError();
    result(name, got, error);
    return got;
}

static HANDLE load_plain(const char *name, const char *text) {
    HANDLE got;
    DWORD error;
    put(name);
    put(":\r\n");
    SetLastError(MARK);
    got = LoadLibraryA(text);
    error = GetLastError();
    result(name, got, error);
    return got;
}

static void widen(const char *text) {
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        wide[i] = (unsigned char)text[i];
    }
    wide[i] = 0;
}

static HANDLE load_wide(const char *name, const char *text) {
    HANDLE got;
    DWORD error;
    put(name);
    put(":\r\n");
    widen(text);
    SetLastError(MARK);
    got = LoadLibraryW(wide);
    error = GetLastError();
    result(name, got, error);
    return got;
}

static void release(const char *name, HANDLE module) {
    BOOL got;
    DWORD error;
    put(name);
    put(":\r\n");
    SetLastError(MARK);
    got = FreeLibrary(module);
    error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void handle(const char *name, const char *text, HANDLE same) {
    HANDLE got;
    DWORD error;
    SetLastError(MARK);
    got = GetModuleHandleA(text);
    error = GetLastError();
    put(name);
    put(got == NULL ? " null" : got == same ? " same" : " other");
    put(" error=");
    put_hex(error);
    put("\r\n");
}

/* モジュールのファイルの名前 (実行ファイルのディレクトリの後)。 */
static void file_of(const char *name, HANDLE module) {
    char path[400];
    DWORD error;
    DWORD i;
    DWORD len;
    SetLastError(MARK);
    len = GetModuleFileNameA(module, path, 400);
    error = GetLastError();
    for (i = 0; i < dir_len && i < len && path[i] == dir[i]; i++) {
    }
    put(name);
    put("=");
    put(len == 0 ? "(none)" : i == dir_len ? &path[i] : "(elsewhere)");
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void call(const char *name, HANDLE module, const char *symbol) {
    PLUG found = (PLUG)GetProcAddress(module, symbol);
    line(name, found == NULL ? 0 : found());
}

static void write_file(const char *tail, const void *bytes, DWORD size) {
    DWORD written = 0;
    HANDLE file = CreateFileA(under(tail), GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    if (size != 0) {
        WriteFile(file, bytes, size, &written, NULL);
    }
    put("write ");
    put(tail);
    put(file != INVALID_HANDLE_VALUE && written == size ? " ok\r\n" : " failed\r\n");
    CloseHandle(file);
}

static void write_resource(DWORD id, const char *tail) {
    HANDLE info = FindResourceA(NULL, ID(id), ID(10));
    write_file(tail, LockResource(LoadResource(NULL, info)), SizeofResource(NULL, info));
}

static HANDLE go;
static HANDLE started;

static DWORD WINAPI early(LPVOID parameter) {
    (void)parameter;
    SetEvent(started);
    WaitForSingleObject(go, INFINITE);
    return 0;
}

static DWORD WINAPI late(LPVOID parameter) {
    (void)parameter;
    return 0;
}

static void join(HANDLE thread) {
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
}

void entry(void) {
    HANDLE top;
    HANDLE base;
    HANDLE thread;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadplug: start\r\n");
    dir_len = GetModuleFileNameA(NULL, dir, 300);
    while (dir_len != 0 && dir[dir_len - 1] != '\\') {
        dir_len--;
    }
    CreateDirectoryA(under("plug"), NULL);
    write_resource(1, "plug\\plugbase.dll");
    write_resource(2, "plug\\plugtop.dll");
    write_resource(3, "plug\\plugfail.dll");
    write_resource(4, "plug\\plugside.dll");
    write_resource(5, "plug\\plugwide.dll");
    write_file("plug\\plugtext.dll", "this is not an image file", 25);
    write_file("plug\\plugempty.dll", NULL, 0);

    load_ex("plain.missing_dependency", "plug\\plugtop.dll", 0);
    handle("plain.top", "plugtop.dll", NULL);

    started = CreateEventA(NULL, FALSE, FALSE, NULL);
    go = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, early, NULL, 0, NULL);
    WaitForSingleObject(started, INFINITE);

    top = load_ex("altered", "plug\\plugtop.dll", ALTERED);
    base = GetModuleHandleA("plugbase.dll");
    handle("handle.top", "plugtop.dll", top);
    handle("handle.top_bare", "PLUGTOP", top);
    handle("handle.base", "plugbase", NULL);
    handle("handle.top_full", under("plug\\plugtop.dll"), top);
    handle("handle.top_elsewhere", under("plugtop.dll"), top);
    file_of("file.top", top);
    file_of("file.base", base);
    call("call.top", top, "plug_top");
    call("call.base", base, "plug_base");
    line("again.same", load_ex("again", "plug\\plugtop.dll", ALTERED) == top);
    line("again_upper.same", load_ex("again_upper", "PLUG\\PLUGTOP.DLL", ALTERED) == top);
    line("bare.same", load_plain("bare", "plugtop.dll") == top);
    line("bare_base.same", load_plain("bare_base", "plugbase.dll") == base);

    put("early:\r\n");
    SetEvent(go);
    join(thread);
    put("late:\r\n");
    join(CreateThread(NULL, 0, late, NULL, 0, NULL));

    release("free.top1", top);
    release("free.top2", top);
    release("free.top3", top);
    handle("freed3.top", "plugtop.dll", top);
    release("free.top4", top);
    handle("freed4.top", "plugtop.dll", top);
    handle("freed4.base", "plugbase.dll", base);
    release("free.stale", top);
    release("free.base", base);
    handle("freed.base", "plugbase.dll", base);

    top = load_ex("both", "plug\\plugtop.dll", ALTERED);
    release("both.free", top);
    handle("both.base", "plugbase.dll", NULL);

    /* 依存として読み込まれただけの DLL のハンドルを放す。 */
    top = load_ex("held", "plug\\plugtop.dll", ALTERED);
    base = GetModuleHandleA("plugbase.dll");
    release("held.free_base", base);
    handle("held.base", "plugbase.dll", base);
    release("held.free_top", top);
    handle("held.top", "plugtop.dll", NULL);
    handle("held.base_after", "plugbase.dll", NULL);

    /* 実行ファイルのディレクトリに依存が無くても、もう読み込んであれば旗 0 で読める。 */
    base = load_ex("first_base", "plug\\plugbase.dll", 0);
    top = load_ex("then_top", "plug\\plugtop.dll", 0);
    release("then.free_base", base);
    handle("then.base", "plugbase.dll", base);
    release("then.free_top", top);
    handle("then.base_after", "plugbase.dll", base);

    /* 四つの DLL を一度に読み込み、スレッドの初めと終わりの知らせの順を問う。 */
    top = load_ex("four", "plug\\plugwide.dll", ALTERED);
    call("call.wide", top, "plug_wide");
    put("four.thread:\r\n");
    join(CreateThread(NULL, 0, late, NULL, 0, NULL));
    release("four.free", top);

    load_ex("fail", "plug\\plugfail.dll", ALTERED);
    handle("fail.top", "plugfail.dll", NULL);
    handle("fail.base", "plugbase.dll", NULL);

    load_ex("none", "plug\\plugnone.dll", ALTERED);
    load_ex("none_plain", "plug\\plugnone.dll", 0);
    load_ex("nodir", "plugno\\plugnone.dll", ALTERED);
    load_ex("text", "plug\\plugtext.dll", ALTERED);
    load_ex("empty", "plug\\plugempty.dll", ALTERED);

    /* 実行ファイルのディレクトリからの相対の名前と、拡張子の無い完全な名前、`/` の区切り。 */
    under("");
    SetCurrentDirectoryA(full);
    base = load_plain("relative", "plug\\plugbase.dll");
    file_of("file.relative", base);
    release("relative.free", base);
    base = load_ex("noext", "plug\\plugbase", ALTERED);
    file_of("file.noext", base);
    release("noext.free", base);
    base = load_ex("slash", "plug/plugbase.dll", ALTERED);
    file_of("file.slash", base);
    release("slash.free", base);

    /* UTF-16 の名前 (LoadLibraryW)。無いファイル、無いディレクトリ、OS の DLL、同じ所の DLL。 */
    load_wide("w.missing", under("plug\\plugbase.dll.dll"));
    load_wide("w.nodir", under("plugno\\plugbase.dll"));
    handle("w.kernel32", "kernel32.dll", load_wide("w.kernel32", "kernel32.dll"));
    base = load_wide("w.base", under("plug\\plugbase.dll"));
    handle("w.base", "plugbase.dll", base);
    release("w.free", base);

    /* 旗 8 の UTF-16 の名前。読み込んだまま終える。 */
    widen(under("plug\\plugtop.dll"));
    put("wide:\r\n");
    SetLastError(MARK);
    top = LoadLibraryExW(wide, NULL, ALTERED);
    i = GetLastError();
    result("wide", top, i);
    put("loadplug: exit\r\n");
    ExitProcess(42);
}
