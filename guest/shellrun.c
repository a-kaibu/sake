/*
 * 実行ファイルを起こす shell32 の ShellExecuteA・ShellExecuteW・ShellExecuteExW と、動詞 NULL の無いファイルの
 * ShellExecuteExA の縦断シナリオ。
 *
 * 親は自分を sr.exe に写し、名前の形 (完全な名前・名前だけ・拡張子なし)、動詞、引数、ディレクトリを変えて起こす。子は
 * 引数の後ろと、今のディレクトリが作業用の sr.dir かを sr.txt に書き、名前付きのイベントを立てる。親はそれを待って写し、
 * 消す。無いファイルと無いディレクトリの答えも書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    DWORD size;
    DWORD mask;
    HANDLE hwnd;
    const void *verb;
    const void *file;
    const void *parameters;
    const void *directory;
    int show;
    HANDLE instance;
    void *id_list;
    const void *class_name;
    void *class_key;
    DWORD hot_key;
    HANDLE icon;
    HANDLE process;
} EXECUTEINFO;

IMPORT HANDLE WINAPI ShellExecuteA(HANDLE hwnd, LPCSTR verb, LPCSTR file, LPCSTR parameters, LPCSTR directory, int show);
IMPORT HANDLE WINAPI ShellExecuteW(HANDLE hwnd, const WCHAR *verb, const WCHAR *file, const WCHAR *parameters,
                                   const WCHAR *directory, int show);
IMPORT BOOL WINAPI ShellExecuteExA(EXECUTEINFO *info);
IMPORT BOOL WINAPI ShellExecuteExW(EXECUTEINFO *info);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *buffer);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
IMPORT BOOL WINAPI CreateDirectoryA(LPCSTR name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(LPCSTR name);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL initial, LPCSTR name);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT void WINAPI Sleep(DWORD milliseconds);

typedef struct {
    DWORD size;
    char *reserved, *desktop, *title;
    DWORD x, y, width, height, columns, rows, fill, flags;
    unsigned short show, reserved_count;
    unsigned char *reserved_bytes;
    HANDLE input, output, error;
} STARTUP;
IMPORT void WINAPI GetStartupInfoA(STARTUP *info);
IMPORT BOOL WINAPI SetEnvironmentVariableA(LPCSTR name, LPCSTR value);

#define MARK 1234u
#define FILL 0xCDCDCDCDu
#define TRIAL_MASK 0x800540u
#define GENERIC_READ 0x80000000u
#define GENERIC_WRITE 0x40000000u
#define CREATE_ALWAYS 2u
#define OPEN_EXISTING 3u

static char exe[260];
static char base[260];
static char full[280];
static char work[280];
static char report[280];
static HANDLE done;

static void join(char *to, const char *name) {
    DWORD i = 0, j = 0;
    while (base[i] != 0) {
        to[i] = base[i];
        i++;
    }
    while (name[j] != 0) {
        to[i++] = name[j++];
    }
    to[i] = 0;
}

static void widen(WCHAR *to, const char *from) {
    while (*from != 0) {
        *to++ = (unsigned char)*from++;
    }
    *to = 0;
}

static int same_text(const char *a, const char *b) {
    for (;; a++, b++) {
        char x = *a >= 'a' && *a <= 'z' ? (char)(*a - 32) : *a;
        char y = *b >= 'a' && *b <= 'z' ? (char)(*b - 32) : *b;
        if (x != y) {
            return 0;
        }
        if (x == 0) {
            return 1;
        }
    }
}

static void child(void) {
    char cwd[280];
    const char *tail = GetCommandLineA();
    int quoted = *tail == '"';
    if (quoted) {
        tail++;
        while (*tail != 0 && *tail != '"') {
            tail++;
        }
        if (*tail == '"') {
            tail++;
        }
    } else {
        while (*tail != 0 && *tail != ' ') {
            tail++;
        }
    }
    out = CreateFileA(report, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    line(" child quoted", (DWORD)quoted);
    /* コマンド行の名前が、実行ファイルのディレクトリから書いた完全な名前か。 */
    {
        const char *name = GetCommandLineA() + quoted;
        DWORD k = 0;
        while (base[k] != 0 && (name[k] | 0x20) == (base[k] | 0x20)) {
            k++;
        }
        line(" child name from the root", (DWORD)(base[k] == 0));
    }
    put(" child tail=[");
    put(tail);
    put("]\r\n");
    GetCurrentDirectoryA(sizeof cwd, cwd);
    line(" child in work directory", (DWORD)same_text(cwd, work));
    {
        DWORD k = 0;
        while (cwd[k] != 0 && (cwd[k] | 0x20) == (base[k] | 0x20)) {
            k++;
        }
        /* 今のディレクトリはドライブの根だけ終わりの \ を持ち、base はいつも持つ。 */
        line(" child in exe directory", (DWORD)(cwd[k] == 0 && (base[k] == 0 || (base[k] == '\\' && base[k + 1] == 0))));
    }
    {
        static STARTUP start;
        GetStartupInfoA(&start);
        line(" child startup flags", start.flags);
        line(" child startup show", start.show);
    }
    CloseHandle(out);
    SetEvent(done);
    ExitProcess(7);
}

/* 子の書いた行を写して消す。 */
static void collect(void) {
    char buffer[512];
    DWORD got = 0, written = 0;
    HANDLE file;
    line(" signalled", WaitForSingleObject(done, 30000));
    /* 子がファイルを閉じてから立てるので、開ける。 */
    file = CreateFileA(report, GENERIC_READ, 7, NULL, OPEN_EXISTING, 0, NULL);
    if (file != (HANDLE)-1) {
        ReadFile(file, buffer, sizeof buffer, &got, NULL);
        WriteFile(out, buffer, got, &written, NULL);
        CloseHandle(file);
        DeleteFileA(report);
    }
    ResetEvent(done);
}

static void result(HANDLE instance) {
    DWORD error = GetLastError();
    line(" instance", (DWORD)(SIZE_T)instance);
    line(" error", error);
}

static void run_a(const char *title, const char *verb, const char *file, const char *parameters, const char *directory) {
    HANDLE instance;
    put(title);
    put("\r\n");
    SetLastError(MARK);
    instance = ShellExecuteA(NULL, verb, file, parameters, directory, 1);
    result(instance);
    if ((SIZE_T)instance > 32) {
        collect();
    }
}

static void run_show(const char *title, const char *file, int show) {
    HANDLE instance;
    put(title);
    put("\r\n");
    SetLastError(MARK);
    instance = ShellExecuteA(NULL, NULL, file, "/c", NULL, show);
    result(instance);
    if ((SIZE_T)instance > 32) {
        collect();
    }
}

static void run_w(const char *title, const char *verb, const char *file, const char *parameters) {
    static WCHAR wide_verb[32], wide_file[280], wide_parameters[64];
    HANDLE instance;
    put(title);
    put("\r\n");
    if (verb != NULL) {
        widen(wide_verb, verb);
    }
    widen(wide_file, file);
    if (parameters != NULL) {
        widen(wide_parameters, parameters);
    }
    SetLastError(MARK);
    instance = ShellExecuteW(NULL, verb != NULL ? wide_verb : NULL, wide_file, parameters != NULL ? wide_parameters : NULL, NULL, 1);
    result(instance);
    if ((SIZE_T)instance > 32) {
        collect();
    }
}

static void run_ex(const char *title, int wide, const char *file, const char *parameters) {
    static WCHAR wide_file[280], wide_parameters[64];
    EXECUTEINFO info;
    unsigned char *bytes = (unsigned char *)&info;
    DWORD i, error, code = FILL;
    BOOL got;
    for (i = 0; i < sizeof info; i++) {
        bytes[i] = 0;
    }
    put(title);
    put("\r\n");
    info.size = sizeof info;
    info.mask = TRIAL_MASK;
    info.show = 1;
    info.process = (HANDLE)FILL;
    info.file = file;
    info.parameters = parameters;
    if (wide) {
        widen(wide_file, file);
        info.file = wide_file;
        if (parameters != NULL) {
            widen(wide_parameters, parameters);
            info.parameters = wide_parameters;
        }
    }
    SetLastError(MARK);
    got = wide ? ShellExecuteExW(&info) : ShellExecuteExA(&info);
    error = GetLastError();
    line(" returned", (DWORD)got);
    line(" error", error);
    line(" instance", (DWORD)(SIZE_T)info.instance);
    line(" process set", info.process != NULL && info.process != (HANDLE)FILL);
    line(" process null", info.process == NULL);
    if (got && info.process != NULL && info.process != (HANDLE)FILL) {
        collect();
        WaitForSingleObject(info.process, 30000);
        GetExitCodeProcess(info.process, &code);
        line(" code", code);
        CloseHandle(info.process);
    }
}

/* 子の報告を待たずに、答えだけを書く。 */
static void answer(const char *title, const char *file, const char *parameters, const char *directory) {
    HANDLE instance;
    put(title);
    put("\r\n");
    SetLastError(MARK);
    instance = ShellExecuteA(NULL, NULL, file, parameters, directory, 0);
    result(instance);
    /* 子は自分のディレクトリに書くので写さず、イベントを立てるまで待って下ろす。 */
    if ((SIZE_T)instance > 32) {
        WaitForSingleObject(done, 30000);
        ResetEvent(done);
    }
}

static void copy(const char *from, const char *to) {
    static char bytes[0x20000];
    DWORD count = 0, written = 0;
    HANDLE source = CreateFileA(from, GENERIC_READ, 1, NULL, OPEN_EXISTING, 0x80, NULL);
    HANDLE target = CreateFileA(to, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    while (ReadFile(source, bytes, sizeof bytes, &count, NULL) && count != 0) {
        WriteFile(target, bytes, count, &written, NULL);
    }
    CloseHandle(source);
    CloseHandle(target);
}

void entry(void) {
    DWORD length, i, slash = 0;
    const char *command = GetCommandLineA();
    int is_child = 0;
    out = GetStdHandle((DWORD)-11);
    length = GetModuleFileNameA(NULL, exe, sizeof exe);
    for (i = 0; i < length; i++) {
        if (exe[i] == '\\') {
            slash = i + 1;
        }
    }
    for (i = 0; i < slash; i++) {
        base[i] = exe[i];
    }
    join(report, "sr.txt");
    join(work, "sr.dir");
    join(full, "sr.exe");
    done = CreateEventA(NULL, 1, 0, "sake.shellrun.done");
    for (i = 0; command[i] != 0; i++) {
        if (command[i] == '/' && command[i + 1] == 'c') {
            is_child = 1;
        }
    }
    /* 引数を NULL で起こす場面の子は、名前で見分ける。 */
    if (length >= 7 && same_text(exe + length - 7, "src.exe")) {
        is_child = 1;
    }
    if (is_child) {
        child();
    }
    copy(exe, full);
    CreateDirectoryA(work, NULL);

    run_a("full name", NULL, full, "/c one \"two three\"", NULL);
    run_a("open verb and directory", "open", full, "/c", work);
    run_a("upper case verb", "OPEN", full, "/c", NULL);
    run_a("bare name", NULL, "sr.exe", "/c", NULL);
    run_a("bare name without extension", NULL, "sr", "/c", NULL);
    run_a("bare name in the directory", NULL, "sr.exe", "/c", work);
    run_a("empty parameters", NULL, "sr.exe", "/c ", NULL);
    run_a("missing file", NULL, "sr.dir\\none.exe", "/c", NULL);
    run_a("missing directory", NULL, "sr.nowhere\\none.exe", "/c", NULL);
    run_a("missing bare name", NULL, "srnone.exe", "/c", NULL);
    run_a("missing working directory", NULL, full, "/c", "sr.nowhere");
    {
        static char inner[280];
        join(inner, "sr.dir\\srd.exe");
        copy(exe, inner);
        run_a("name in the directory", NULL, "srd.exe", "/c", work);
        run_a("name only in the other directory", NULL, "srd.exe", "/c", NULL);
        run_a("relative name", NULL, "sr.dir\\srd.exe", "/c", NULL);
        run_a("relative name with directory", NULL, "..\\sr.exe", "/c", work);
        run_a("relative name from the current directory", NULL, "sr.dir\\srd.exe", "/c", work);
        run_a("empty directory", NULL, "sr.exe", "/c", "");
        run_a("quoted file", NULL, "\"sr.exe\"", "/c", NULL);
        run_a("null parameters and missing", NULL, "sr.exe.none", NULL, NULL);
        Sleep(200);
        DeleteFileA(inner);
    }
    {
        static char bare[280];
        join(bare, "src.exe");
        copy(exe, bare);
        run_a("null parameters", NULL, "src.exe", NULL, NULL);
        run_a("empty text parameters", NULL, "src.exe", "", NULL);
        SetCurrentDirectoryA(work);
        run_a("bare name beside the executable", NULL, "src.exe", "/c", NULL);
        run_a("bare name beside the executable with directory", NULL, "src.exe", "/c", work);
        SetCurrentDirectoryA(base);
        Sleep(200);
        DeleteFileA(bare);
    }
    {
        static char listed[280];
        join(listed, "sr.dir\\srp.exe");
        copy(exe, listed);
        SetEnvironmentVariableA("PATH", work);
        answer("name only in PATH", "srp.exe", "/c", NULL);
        answer("name only in PATH without extension", "srp", "/c", NULL);
        answer("name only in PATH with directory", "srp.exe", "/c", base);
        DeleteFileA(listed);
    }
    run_show("show hidden", "sr.exe", 0);
    run_show("show maximized", "sr.exe", 3);
    run_show("show no activate", "sr.exe", 4);
    run_show("show default", "sr.exe", 10);
    run_a("relative name with missing directory", NULL, "sr.dir\\..\\sr.exe", "/c", "sr.nowhere");
    run_a("relative directory", NULL, "sr.exe", "/c", "sr.dir");
    {
        EXECUTEINFO info;
        unsigned char *bytes = (unsigned char *)&info;
        DWORD i;
        for (i = 0; i < sizeof info; i++) {
            bytes[i] = 0;
        }
        info.size = sizeof info;
        info.mask = TRIAL_MASK;
        info.show = 1;
        info.file = full;
        info.parameters = "/c";
        info.directory = work;
        put("ex with directory\r\n");
        line(" returned", (DWORD)ShellExecuteExA(&info));
        line(" instance", (DWORD)(SIZE_T)info.instance);
        if (info.process != NULL) {
            collect();
            WaitForSingleObject(info.process, 30000);
            CloseHandle(info.process);
        }
    }
    {
        HANDLE instance;
        put("unknown window\r\n");
        SetLastError(MARK);
        instance = ShellExecuteA((HANDLE)0x12345, NULL, "sr.exe", "/c", NULL, 1);
        result(instance);
        if ((SIZE_T)instance > 32) {
            collect();
        }
        put("unknown window and missing\r\n");
        SetLastError(MARK);
        instance = ShellExecuteA((HANDLE)0x12345, NULL, "srnone.exe", "/c", NULL, 1);
        result(instance);
    }
    run_w("wide full name", "open", full, "/c wide");
    run_w("wide missing", NULL, "srnone.exe", NULL);
    run_ex("wide ex", 1, full, "/c ex");
    run_ex("wide ex missing", 1, "srnone.exe", NULL);
    run_ex("ex missing without verb", 0, "C:\\sr.nowhere\\none.exe", NULL);

    Sleep(200);
    DeleteFileA(full);
    RemoveDirectoryA(work);
    ExitProcess(42);
}
