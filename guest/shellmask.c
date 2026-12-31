/*
 * ShellExecuteExA の構造体の形 (cbSize・fMask・読まない欄・nShow)、動詞、関連付けの無いファイルの答えの縦断シナリオ。
 *
 * 親は自分を sm.exe に写して起こす。子は起動の情報を sm.txt に書き、名前付きのイベントを立てる。失敗しうる呼び出しは
 * SEE_MASK_FLAG_NO_UI を付ける (確認の窓を出さない)。各呼び出しの前に最後のエラーを 1234 にする。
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

static void child(void) {
    static STARTUP start;
    const char *tail = GetCommandLineA();
    while (*tail != 0 && !(tail[0] == ' ' && tail[1] == '/')) {
        tail++;
    }
    out = CreateFileA(report, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    put(" child tail=[");
    put(tail);
    put("]\r\n");
    GetStartupInfoA(&start);
    line(" child startup flags", start.flags);
    line(" child startup show", start.show);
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


typedef struct {
    DWORD size;
    DWORD mask;
    DWORD show;
    const char *verb;
    const char *file;
    const char *parameters;
    int junk;
} SHAPE;

#define NO_UI 0x400u
#define NOCLOSE 0x40u

static void result(HANDLE instance) {
    DWORD error = GetLastError();
    line(" instance", (DWORD)(SIZE_T)instance);
    line(" error", error);
}

static EXECUTEINFO info;

/* 形 `shape` で起こし、答えと構造体の欄を書く。起きた子は報告を待つ。 */
static void attempt(const char *title, const SHAPE *shape) {
    unsigned char *bytes = (unsigned char *)&info;
    DWORD i, error, code = FILL;
    BOOL got;
    for (i = 0; i < sizeof info; i++) {
        bytes[i] = 0;
    }
    put(title);
    put("\r\n");
    info.size = shape->size;
    info.mask = shape->mask;
    info.show = (int)shape->show;
    info.verb = shape->verb;
    info.file = shape->file;
    info.parameters = shape->parameters;
    info.process = (HANDLE)FILL;
    info.instance = (HANDLE)FILL;
    if (shape->junk) {
        info.hwnd = (HANDLE)0x12345;
        info.id_list = (void *)0x2000;
        info.class_name = "sake.no.class";
        info.class_key = (void *)0x3000;
        info.hot_key = 0x0641;
        info.icon = (HANDLE)0x4000;
    }
    SetLastError(MARK);
    got = ShellExecuteExA(&info);
    error = GetLastError();
    line(" returned", (DWORD)got);
    line(" error", error);
    line(" size after", info.size);
    line(" mask after", info.mask);
    line(" instance", (DWORD)(SIZE_T)info.instance);
    line(" process kept", info.process == (HANDLE)FILL);
    line(" process null", info.process == NULL);
    if (got && (shape->file != NULL)) {
        collect();
        if (info.process != NULL && info.process != (HANDLE)FILL) {
            WaitForSingleObject(info.process, 30000);
            GetExitCodeProcess(info.process, &code);
            line(" code", code);
            CloseHandle(info.process);
        }
    }
}

static void masks(void) {
    static const struct {
        const char *title;
        DWORD mask;
    } list[] = {
        {"mask zero", 0},
        {"mask nocloseprocess", NOCLOSE},
        {"mask noasync", 0x100},
        {"mask no ui", NO_UI},
        {"mask no console", 0x8000},
        {"mask async ok", 0x100000},
        {"mask no zone checks", 0x800000},
        {"mask noclose no ui", NOCLOSE | NO_UI},
        {"mask noclose noasync no ui", NOCLOSE | 0x100 | NO_UI},
        {"mask unicode", NOCLOSE | 0x4000},
        {"mask env substitution", NOCLOSE | 0x200},
        {"mask wait for input idle", NOCLOSE | 0x2000000},
        {"mask log usage", NOCLOSE | 0x4000000},
        {"mask async ok noasync", 0x100000 | 0x100},
        {"mask async ok noclose", 0x100000 | NOCLOSE},
        {"mask async ok no ui", 0x100000 | NO_UI},
    };
    DWORD i;
    SHAPE shape = {sizeof info, 0, 1, NULL, full, "/c", 0};
    for (i = 0; i < sizeof list / sizeof list[0]; i++) {
        shape.mask = list[i].mask;
        attempt(list[i].title, &shape);
    }
}

static void shapes(void) {
    static const DWORD shows[] = {2, 5, 6, 7, 8, 9, 11, 0x10001u};
    static const DWORD sizes[] = {0, 56, 64, 112};
    static const char *const size_names[] = {"size zero", "size 56", "size 64", "size 112"};
    static const char *const show_names[] = {"show 2",  "show 5", "show 6",  "show 7",
                                             "show 8",  "show 9", "show 11", "show high word"};
    SHAPE shape = {sizeof info, NOCLOSE | NO_UI, 1, NULL, full, "/c", 0};
    DWORD i;
    shape.junk = 1;
    attempt("unused fields filled", &shape);
    shape.junk = 0;
    for (i = 0; i < 4; i++) {
        shape.size = sizes[i];
        attempt(size_names[i], &shape);
    }
    shape.size = sizeof info;
    for (i = 0; i < 8; i++) {
        shape.show = shows[i];
        attempt(show_names[i], &shape);
    }
    shape.show = 1;
    shape.mask = NOCLOSE | NO_UI | 0x200;
    shape.file = "%SM_DIR%sm.exe";
    shape.parameters = "/c %SM_TAG%";
    SetEnvironmentVariableA("SM_DIR", base);
    SetEnvironmentVariableA("SM_TAG", "tag");
    attempt("environment in the name", &shape);
    shape.mask = NOCLOSE | NO_UI;
    attempt("environment without the flag", &shape);
}

static void refusals(void) {
    static char other[280], plain[280];
    /* どれかが起こせても子として終わるように、引数はいつも /c。 */
    SHAPE shape = {sizeof info, NOCLOSE | NO_UI, 1, NULL, NULL, "/c", 0};
    DWORD written = 0;
    HANDLE file;
    join(other, "sm.dir\\data.sakeq");
    join(plain, "sm.dir\\plain");
    file = CreateFileA(other, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    WriteFile(file, "x", 1, &written, NULL);
    CloseHandle(file);
    file = CreateFileA(plain, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    CloseHandle(file);

    shape.file = other;
    attempt("unknown extension", &shape);
    shape.file = plain;
    attempt("no extension file", &shape);
    shape.file = full;
    shape.verb = "sakeverb";
    attempt("unknown verb", &shape);
    shape.verb = "print";
    attempt("print an executable", &shape);
    shape.verb = "edit";
    attempt("edit an executable", &shape);
    shape.verb = "";
    attempt("empty verb", &shape);
    shape.verb = NULL;
    shape.file = "C:\\sm.nowhere\\none.sakeq";
    attempt("missing with unknown extension", &shape);
    shape.verb = "sakeverb";
    shape.file = "C:\\sm.nowhere\\none.exe";
    attempt("missing with unknown verb", &shape);
    shape.verb = NULL;
    shape.mask = NO_UI;
    attempt("missing without handle", &shape);
    DeleteFileA(other);
    DeleteFileA(plain);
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

static void directories(void) {
    static char inner[300];
    EXECUTEINFO info_directory;
    unsigned char *bytes = (unsigned char *)&info_directory;
    DWORD i;
    for (i = 0; i < sizeof info_directory; i++) {
        bytes[i] = 0;
    }
    SetEnvironmentVariableA("SM_DIR", base);
    info_directory.size = sizeof info_directory;
    info_directory.mask = NOCLOSE | NO_UI | 0x200;
    info_directory.show = 1;
    info_directory.file = "sm.exe";
    info_directory.parameters = "/c";
    info_directory.directory = "%SM_DIR%sm.dir";
    put("environment in the directory\r\n");
    join(inner, "sm.dir\\sm.exe");
    copy(exe, inner);
    line(" returned", (DWORD)ShellExecuteExA(&info_directory));
    if (info_directory.process != NULL) {
        collect();
        WaitForSingleObject(info_directory.process, 30000);
        CloseHandle(info_directory.process);
    }
    Sleep(200);
    DeleteFileA(inner);
}

static void plain_unknown_verb(void) {
    HANDLE instance;
    put("plain unknown verb\r\n");
    SetLastError(MARK);
    instance = ShellExecuteA(NULL, "sakeverb", full, "/c", NULL, 1);
    result(instance);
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
    join(report, "sm.txt");
    join(work, "sm.dir");
    join(full, "sm.exe");
    done = CreateEventA(NULL, 1, 0, "sake.shellmask.done");
    for (i = 0; command[i] != 0; i++) {
        if (command[i] == '/' && command[i + 1] == 'c') {
            is_child = 1;
        }
    }
    if (is_child) {
        child();
    }
    copy(exe, full);
    CreateDirectoryA(work, NULL);
    masks();
    shapes();
    refusals();
    directories();
    plain_unknown_verb();
    Sleep(200);
    DeleteFileA(full);
    RemoveDirectoryA(work);
    ExitProcess(42);
}
