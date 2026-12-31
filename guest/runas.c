/*
 * 管理者に上げて起こし直す (shell32 の ShellExecuteExA の動詞 runas)。体験版 c02c の Inno Setup の子 trial.tmp は、管理者に
 * 上げていないと、SHELLEXECUTEINFOA (fMask 0x800540 = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI |
 * SEE_MASK_NOZONECHECKS、hwnd NULL、nShow 1) の runas で起動役の trial.exe を起こし直す。UAC の確認では「はい」を押す。
 *
 * 親: 自分の実行ファイルを引数 /child で runas に起こし、答え・最後のエラー (呼ぶ前に 1234)・hInstApp・hProcess が 0 でないか
 * を書き、子の終わりを待って終了コードを書く。子が実行ファイルの隣の runas.child.txt に書いた行を写して消す。無い実行
 * ファイルの runas と、動詞 NULL で自分を起こす (昇格しない) 答えも書く。
 * 子: 引数の後ろ、今のディレクトリが実行ファイルのディレクトリか、昇格の種類 (TokenElevationType)・昇格したか・組み込みの
 * Administrators に入るか、最後のエラーを書いて終了コード 7 で終わる。
 */
#include "out.h"

typedef struct {
    DWORD size;
    DWORD mask;
    HANDLE hwnd;
    const char *verb;
    const char *file;
    const char *parameters;
    const char *directory;
    int show;
    HANDLE instance;
    void *id_list;
    const char *class_name;
    void *class_key;
    DWORD hot_key;
    HANDLE icon;
    HANDLE process;
} EXECUTEINFO;

typedef struct {
    unsigned char value[6];
} AUTHORITY;

IMPORT BOOL WINAPI ShellExecuteExA(EXECUTEINFO *info);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *buffer);
IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI GetTokenInformation(HANDLE token, DWORD kind, void *buffer, DWORD length, DWORD *written);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI AllocateAndInitializeSid(const AUTHORITY *authority, unsigned char count, DWORD s0, DWORD s1, DWORD s2, DWORD s3, DWORD s4, DWORD s5, DWORD s6, DWORD s7, void **sid);
IMPORT BOOL WINAPI CheckTokenMembership(HANDLE token, void *sid, BOOL *member);
IMPORT void *WINAPI FreeSid(void *sid);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);

#define MARK 1234u
#define FILL 0xCDCDCDCDu
#define TRIAL_MASK 0x800540u
#define INFINITE_WAIT 0xFFFFFFFFu
#define GENERIC_READ 0x80000000u
#define GENERIC_WRITE 0x40000000u
#define CREATE_ALWAYS 2u
#define OPEN_EXISTING 3u

static const AUTHORITY NT = {{0, 0, 0, 0, 0, 5}};
static char exe[260];
static char report[280];

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 実行ファイルのパスと、その隣の runas.child.txt のパス。ディレクトリの長さを返す (最後の \ まで)。 */
static DWORD paths(void) {
    DWORD n = GetModuleFileNameA(NULL, exe, sizeof exe);
    DWORD dir = 0;
    DWORD i;
    const char *name = "runas.child.txt";
    for (i = 0; i < n; i++) {
        report[i] = exe[i];
        if (exe[i] == '\\') {
            dir = i + 1;
        }
    }
    for (i = 0; name[i] != 0; i++) {
        report[dir + i] = name[i];
    }
    report[dir + i] = 0;
    return dir;
}

static int same_text(const char *a, const char *b, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        char x = a[i];
        char y = b[i];
        if (x >= 'a' && x <= 'z') {
            x = (char)(x - 32);
        }
        if (y >= 'a' && y <= 'z') {
            y = (char)(y - 32);
        }
        if (x != y) {
            return 0;
        }
    }
    return 1;
}

static void child(DWORD dir) {
    char cwd[260];
    const char *line_text = GetCommandLineA();
    const char *tail = line_text;
    HANDLE token = NULL;
    DWORD value = FILL;
    DWORD written = 0;
    void *sid = NULL;
    BOOL member = (BOOL)FILL;
    DWORD n;
    out = CreateFileA(report, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    if (*tail == '"') {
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
    put("child quoted=");
    put_hex(line_text[0] == '"');
    put(" tail=[");
    put(tail);
    put("]\r\n");
    n = GetCurrentDirectoryA(sizeof cwd, cwd);
    put("child cwd.exe_dir=");
    /* 今のディレクトリは、ドライブの根 (C:\ 、終わりの \ を含む) の他は終わりの \ を含まない。 */
    put_hex((dir == 3 ? n == 3 : n + 1 == dir) && same_text(cwd, exe, n));
    put(" cwd.system32=");
    put_hex(n == 19 && same_text(cwd, "C:\\Windows\\system32", 19));
    put("\r\n");
    OpenProcessToken(GetCurrentProcess(), 8, &token);
    GetTokenInformation(token, 18, &value, 4, &written);
    put("child");
    field("type", value);
    GetTokenInformation(token, 20, &value, 4, &written);
    field("elevation", value);
    AllocateAndInitializeSid(&NT, 2, 32, 544, 0, 0, 0, 0, 0, 0, &sid);
    CheckTokenMembership(NULL, sid, &member);
    field("admins", (DWORD)member);
    FreeSid(sid);
    CloseHandle(token);
    put("\r\n");
    CloseHandle(out);
    ExitProcess(7);
}

static void execute(const char *name, const char *verb, const char *file, const char *parameters) {
    EXECUTEINFO info;
    BOOL got;
    DWORD error;
    DWORD code = FILL;
    DWORD waited;
    unsigned char *bytes = (unsigned char *)&info;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        bytes[i] = 0;
    }
    info.size = sizeof info;
    info.mask = TRIAL_MASK;
    info.verb = verb;
    info.file = file;
    info.parameters = parameters;
    info.show = 1;
    info.process = (HANDLE)FILL;
    SetLastError(MARK);
    got = ShellExecuteExA(&info);
    error = GetLastError();
    put(name);
    field("returned", (DWORD)got);
    field("error", error);
    field("instance", (DWORD)(__SIZE_TYPE__)info.instance);
    field("process.nonzero", info.process != NULL && info.process != (HANDLE)FILL);
    field("process.null", info.process == NULL);
    put("\r\n");
    if (!got || info.process == NULL || info.process == (HANDLE)FILL) {
        return;
    }
    waited = WaitForSingleObject(info.process, INFINITE_WAIT);
    GetExitCodeProcess(info.process, &code);
    put(name);
    field("waited", waited);
    field("code", code);
    field("closed", (DWORD)CloseHandle(info.process));
    put("\r\n");
}

static void copy_report(void) {
    char buffer[512];
    DWORD got = 0;
    HANDLE file = CreateFileA(report, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    if (file == (HANDLE)(__PTRDIFF_TYPE__)-1) {
        put("report missing\r\n");
        return;
    }
    ReadFile(file, buffer, sizeof buffer - 1, &got, NULL);
    CloseHandle(file);
    buffer[got] = 0;
    put(buffer);
    DeleteFileA(report);
}

void entry(void) {
    DWORD dir = paths();
    const char *line_text = GetCommandLineA();
    DWORD i;
    for (i = 0; line_text[i] != 0; i++) {
        if (line_text[i] == '/' && line_text[i + 1] == 'c' && line_text[i + 2] == 'h') {
            child(dir);
        }
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("runas: start\r\n");
    execute("runas", "runas", exe, "/child");
    copy_report();
    execute("plain", NULL, exe, "/child");
    copy_report();
    execute("missing", "runas", "C:\\sake-no-such-file.exe", NULL);
    put("runas: end\r\n");
    ExitProcess(42);
}
