/*
 * 開いたファイルの道筋、環境変数の W 版、機械の名前、NT の読み書きと状態の番号、待機可能タイマの Ex、文脈の写し、乱数。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD status;
    DWORD information;
} IoStatus;

IMPORT HANDLE WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);

static DWORD(WINAPI *final_path)(HANDLE file, WCHAR *into, DWORD size, DWORD flags);
static BOOL(WINAPI *set_environment)(const WCHAR *name, const WCHAR *value);
static DWORD(WINAPI *get_environment)(const WCHAR *name, WCHAR *into, DWORD size);
static BOOL(WINAPI *computer_name)(DWORD kind, WCHAR *into, DWORD *size);
static HANDLE(WINAPI *timer_ex)(void *security, const WCHAR *name, DWORD flags, DWORD access);
static BOOL(WINAPI *set_timer)(HANDLE timer, const LONGLONG *due, LONG period, void *routine, void *data, BOOL resume);
static void(WINAPI *capture)(DWORD *context);
static LONG(WINAPI *nt_read)(HANDLE file, HANDLE event, void *apc, void *data, IoStatus *status, void *into, DWORD size, LONGLONG *offset, DWORD *key);
static LONG(WINAPI *nt_write)(HANDLE file, HANDLE event, void *apc, void *data, IoStatus *status, const void *from, DWORD size, LONGLONG *offset, DWORD *key);
static DWORD(WINAPI *dos_error)(DWORD status);
static BOOL(WINAPI *profile)(HANDLE token, WCHAR *into, DWORD *size);
static BOOL(WINAPI *open_token)(HANDLE process, DWORD access, HANDLE *token);
static BOOL(WINAPI *prng)(unsigned char *into, SIZE_T size);
static BOOL(WINAPI *set_information)(HANDLE file, DWORD kind, void *data, DWORD size);
static int(WINAPI *compare)(DWORD locale, DWORD flags, const WCHAR *a, int a_len, const WCHAR *b, int b_len);

#define SENTINEL 0x1234u
static WCHAR wide[512];

static void tell(const char *name, DWORD value) {
    DWORD error = GetLastError();
    line(name, value);
    line(" error", error);
    SetLastError(SENTINEL);
}

static void show(const char *name, const WCHAR *text, DWORD most) {
    char byte[2] = {0, 0};
    DWORD i;
    put(name);
    put(" [");
    for (i = 0; i < most && text[i] != 0; i++) {
        byte[0] = text[i] < 0x80 ? (char)text[i] : '?';
        put(byte);
    }
    put("]\r\n");
}

/* 道筋の終わりの名前だけを見せる (置き場は機械ごとに違う)。 */
static void tail(const char *name, const WCHAR *text) {
    const WCHAR *at = text;
    const WCHAR *last = text;
    while (*at != 0) {
        if (*at == '\\') {
            last = at;
        }
        at++;
    }
    show(name, text, 7);
    show(name, last, 64);
}

static void paths(void) {
    static const DWORD FLAGS[] = {0, 1, 2, 4, 8, 3, 0x10};
    DWORD i;
    HANDLE file = CreateFileA("RgMisc.TMP", GENERIC_READ | GENERIC_WRITE, 7, NULL, CREATE_ALWAYS, 0, NULL);
    HANDLE again = CreateFileA("rgmisc.tmp", GENERIC_READ, 7, NULL, OPEN_EXISTING, 0, NULL);
    HANDLE directory = CreateFileA(".", GENERIC_READ, 7, NULL, OPEN_EXISTING, 0x02000000, NULL);
    HANDLE root = CreateFileA("C:\\", 0, 7, NULL, OPEN_EXISTING, 0x02000000, NULL);
    HANDLE event = CreateEventA(NULL, FALSE, FALSE, NULL);
    DWORD whole;
    SetLastError(SENTINEL);
    for (i = 0; i < sizeof(FLAGS) / sizeof(FLAGS[0]); i++) {
        DWORD len;
        wide[0] = 0;
        len = final_path(again, wide, 512, FLAGS[i]);
        line("final.flags", FLAGS[i]);
        tell(" ok", len != 0);
        if (FLAGS[i] == 0 || FLAGS[i] == 8) {
            tail(" path", wide);
        }
    }
    whole = final_path(again, wide, 512, 0);
    {
        DWORD len = 0;
        while (wide[len] != 0) {
            len++;
        }
        tell("final.counts", whole - len);
    }
    wide[0] = '~';
    tell("final.short", final_path(again, wide, whole, 0) - whole);
    line(" kept", wide[0]);
    wide[0] = '~';
    tell("final.exact", final_path(again, wide, whole + 1, 0) - whole);
    tell("final.none", final_path(again, NULL, 0, 0) - whole);
    tell("final.directory", final_path(directory, wide, 512, 0) != 0);
    line(" slash", wide[final_path(directory, wide, 512, 0) - 1] == '\\');
    SetLastError(SENTINEL);
    tell("final.root", final_path(root, wide, 512, 0));
    show(" root", wide, 64);
    tell("final.event", final_path(event, wide, 512, 0));
    tell("final.null", final_path(NULL, wide, 512, 0));
    tell("final.output", final_path(GetStdHandle(STD_OUTPUT_HANDLE), wide, 512, 0));
    {
        LONGLONG end = 5;
        LONGLONG size = 0;
        DWORD dispose = 1;
        tell("info.end", (DWORD)set_information(file, 6, &end, 8));
        GetFileSizeEx(file, &size);
        line(" size", (DWORD)size);
        SetLastError(SENTINEL);
        tell("info.end.short", (DWORD)set_information(file, 6, &end, 4));
        tell("info.end.denied", (DWORD)set_information(again, 6, &end, 8));
        tell("info.dispose.denied", (DWORD)set_information(file, 4, &dispose, 1));
        tell("info.unknown", (DWORD)set_information(file, 0x55, &dispose, 4));
    }
    CloseHandle(event);
    CloseHandle(root);
    CloseHandle(directory);
    CloseHandle(again);
    CloseHandle(file);
    DeleteFileA("rgmisc.tmp");
}

static void environment(void) {
    SetLastError(SENTINEL);
    tell("env.set", (DWORD)set_environment(L"SAKE_ONE", L"v\u00e9\u3042"));
    tell("env.get", get_environment(L"sake_one", wide, 512));
    line(" third", wide[2]);
    SetLastError(SENTINEL);
    tell("env.small", get_environment(L"SAKE_ONE", wide, 3));
    tell("env.empty", (DWORD)set_environment(L"SAKE_ONE", L""));
    tell("env.get.empty", get_environment(L"SAKE_ONE", wide, 512));
    tell("env.remove", (DWORD)set_environment(L"SAKE_ONE", NULL));
    tell("env.get.removed", get_environment(L"SAKE_ONE", wide, 512));
    tell("env.remove.again", (DWORD)set_environment(L"SAKE_ONE", NULL));
    tell("env.equals", (DWORD)set_environment(L"A=B", L"x"));
    tell("env.equals.first", (DWORD)set_environment(L"=SAKE", L"x"));
    tell("env.get.equals", get_environment(L"=SAKE", wide, 512));
    tell("env.noname", (DWORD)set_environment(L"", L"x"));
    tell("env.null", (DWORD)set_environment(NULL, L"x"));
}

static void names(void) {
    DWORD kind;
    for (kind = 0; kind < 10; kind++) {
        DWORD size = 512;
        DWORD need = 0;
        DWORD len = 0;
        line("computer", kind);
        wide[0] = 0;
        SetLastError(SENTINEL);
        tell(" none", (DWORD)computer_name(kind, NULL, &need));
        tell(" whole", (DWORD)computer_name(kind, wide, &size));
        while (wide[len] != 0) {
            len++;
        }
        line(" counted", size - len);
        line(" needed", need - len);
    }
    {
        HANDLE token = NULL;
        DWORD size = 0;
        DWORD len = 0;
        open_token((HANDLE)-1, 8, &token);
        SetLastError(SENTINEL);
        tell("profile.none", (DWORD)profile(token, NULL, &size));
        kind = size;
        size = 512;
        tell("profile", (DWORD)profile(token, wide, &size));
        while (wide[len] != 0) {
            len++;
        }
        line(" size", size - len);
        line(" need", kind - len);
        size = 3;
        SetLastError(SENTINEL);
        tell("profile.small", (DWORD)profile(token, wide, &size));
        line(" need", size - len);
        CloseHandle(token);
    }
}

static void native(void) {
    static const DWORD STATUSES[] = {0, 0x103, 0x80000005, 0xC0000005, 0xC0000008, 0xC000000D, 0xC0000011, 0xC0000022, 0xC0000034, 0xC0000035,
                                     0xC000003A, 0xC0000043, 0xC0000054, 0xC0000055, 0xC00000B0, 0xC00000B1, 0xC0000101, 0xC000014B, 0xC0000120,
                                     0xC0070005, 0x12345678, 0xCFFFFFFF, 0xC00000E8, 0x40000003};
    HANDLE file = CreateFileA("rgmisc.tmp", GENERIC_READ | GENERIC_WRITE, 7, NULL, CREATE_ALWAYS, 0, NULL);
    IoStatus status = {0x55, 0x55};
    LONGLONG offset = 2;
    DWORD i;
    char into[8] = "-------";
    for (i = 0; i < sizeof(STATUSES) / sizeof(STATUSES[0]); i++) {
        line("status", STATUSES[i]);
        SetLastError(SENTINEL);
        tell(" dos", dos_error(STATUSES[i]));
    }
    tell("nt.write", (DWORD)nt_write(file, NULL, NULL, NULL, &status, "abcdef", 6, NULL, NULL));
    line(" status", status.status);
    line(" count", status.information);
    tell("nt.read.end", (DWORD)nt_read(file, NULL, NULL, NULL, &status, into, 4, NULL, NULL));
    line(" status", status.status);
    line(" count", status.information);
    tell("nt.read", (DWORD)nt_read(file, NULL, NULL, NULL, &status, into, 3, &offset, NULL));
    line(" status", status.status);
    line(" count", status.information);
    put(into);
    line(" position", SetFilePointer(file, 0, NULL, 1));
    SetLastError(SENTINEL);
    tell("nt.read.null", (DWORD)nt_read(NULL, NULL, NULL, NULL, &status, into, 3, NULL, NULL));
    tell("nt.read.zero", (DWORD)nt_read(file, NULL, NULL, NULL, &status, into, 0, NULL, NULL));
    tell("nt.write.buffer", (DWORD)nt_write(file, NULL, NULL, NULL, &status, (void *)16, 3, NULL, NULL));
    tell("nt.read.buffer", (DWORD)nt_read(file, NULL, NULL, NULL, &status, (void *)16, 3, &offset, NULL));
    CloseHandle(file);
    DeleteFileA("rgmisc.tmp");
}

static void timers(void) {
    static const DWORD FLAGS[] = {0, 1, 2, 3, 4};
    DWORD i;
    for (i = 0; i < 5; i++) {
        LONGLONG due = -10000;
        HANDLE timer;
        line("timer.flags", FLAGS[i]);
        SetLastError(SENTINEL);
        timer = timer_ex(NULL, NULL, FLAGS[i], 0x1F0003);
        tell(" made", timer != NULL);
        if (timer != NULL) {
            tell(" set", (DWORD)set_timer(timer, &due, 0, NULL, NULL, FALSE));
            tell(" first", WaitForSingleObject(timer, 1000));
            tell(" second", WaitForSingleObject(timer, 0));
            CloseHandle(timer);
        }
    }
}

static void others(void) {
    static DWORD context[0x2CC / 4];
    unsigned char random[32];
    DWORD i;
    DWORD same = 0;
    capture(context);
    line("context.flags", context[0]);
    line("context.eip", context[0xB8 / 4] >= (DWORD)(void *)others && context[0xB8 / 4] < (DWORD)(void *)others + 0x400);
    line("context.esp", context[0xC4 / 4] - (DWORD)(void *)&same < 0x200 || (DWORD)(void *)&same - context[0xC4 / 4] < 0x200);
    line("context.cs", context[0xBC / 4]);
    line("context.ss", context[0xC8 / 4]);
    line("context.ds", context[0x98 / 4]);
    line("context.fs", context[0x90 / 4]);
    for (i = 0; i < 32; i++) {
        random[i] = 0;
    }
    SetLastError(SENTINEL);
    tell("prng", (DWORD)prng(random, 32));
    for (i = 0; i < 32; i++) {
        same += random[i] == 0;
    }
    line(" filled", same < 8);
    tell("prng.none", (DWORD)prng(random, 0));
    tell("compare.less", (DWORD)compare(0x7F, 1, L"abc", -1, L"ABD", -1));
    tell("compare.same", (DWORD)compare(0x7F, 1, L"abc", -1, L"ABC", -1));
    tell("compare.counted", (DWORD)compare(0x7F, 0, L"abcd", 3, L"abce", 3));
    tell("compare.null", (DWORD)compare(0x7F, 0, NULL, 3, L"abce", 3));
    tell("compare.flags", (DWORD)compare(0x7F, 0x80000000u, L"a", 1, L"a", 1));
}

void entry(void) {
    HANDLE kernel32 = LoadLibraryA("kernel32.dll");
    HANDLE ntdll = LoadLibraryA("ntdll.dll");
    HANDLE advapi32 = LoadLibraryA("advapi32.dll");
    HANDLE userenv = LoadLibraryA("userenv.dll");
    HANDLE primitives = LoadLibraryA("bcryptprimitives.dll");
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    *(HANDLE *)&final_path = GetProcAddress(kernel32, "GetFinalPathNameByHandleW");
    *(HANDLE *)&set_environment = GetProcAddress(kernel32, "SetEnvironmentVariableW");
    *(HANDLE *)&get_environment = GetProcAddress(kernel32, "GetEnvironmentVariableW");
    *(HANDLE *)&computer_name = GetProcAddress(kernel32, "GetComputerNameExW");
    *(HANDLE *)&timer_ex = GetProcAddress(kernel32, "CreateWaitableTimerExW");
    *(HANDLE *)&set_timer = GetProcAddress(kernel32, "SetWaitableTimer");
    *(HANDLE *)&capture = GetProcAddress(kernel32, "RtlCaptureContext");
    *(HANDLE *)&set_information = GetProcAddress(kernel32, "SetFileInformationByHandle");
    *(HANDLE *)&compare = GetProcAddress(kernel32, "CompareStringW");
    *(HANDLE *)&nt_read = GetProcAddress(ntdll, "NtReadFile");
    *(HANDLE *)&nt_write = GetProcAddress(ntdll, "NtWriteFile");
    *(HANDLE *)&dos_error = GetProcAddress(ntdll, "RtlNtStatusToDosError");
    *(HANDLE *)&open_token = GetProcAddress(advapi32, "OpenProcessToken");
    *(HANDLE *)&profile = GetProcAddress(userenv, "GetUserProfileDirectoryW");
    *(HANDLE *)&prng = GetProcAddress(primitives, "ProcessPrng");
    environment();
    names();
    native();
    timers();
    others();
    paths();
    ExitProcess(42);
}
