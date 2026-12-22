/*
 * ローダの錠の縦断シナリオ: 一つのスレッドが DLL の初期化の関数 (DllMain) の途中にいる間、他のスレッドの呼び出しが待つか
 * (kernel32 の LoadLibraryA・FreeLibrary・GetModuleHandleA・GetModuleFileNameA・GetProcAddress・CreateThread・スレッドの終わりと FLS の後始末)。
 *
 * 前もって一つの仕事に一つのスレッドを起こして合図を待たせておく。仕事ごとに DLL を読み込み、初めの知らせの中 (loaderlock_held) で
 * その仕事だけを始めさせて、終わりの合図を 200 ミリ秒待つ。held.<仕事> はその答え (0 は終わった、0x102 は待ったまま)。読み込みが
 * 戻った後で after.<仕事> に終わりを待った答えと、仕事の結果を書き、DLL を放してから次の仕事に移る (待っている仕事は一つだけなので、
 * 待つ仕事どうしの順は関わらない)。仕事のスレッドは何も書かない。
 */
#include "out.h"

typedef void *HINSTANCE;

IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HINSTANCE module);
IMPORT HINSTANCE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HINSTANCE module, LPCSTR name);
IMPORT HANDLE WINAPI FindResourceA(HINSTANCE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HINSTANCE module, HANDLE info);
IMPORT void *WINAPI LockResource(HANDLE data);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
IMPORT DWORD WINAPI SizeofResource(HINSTANCE module, HANDLE info);

typedef void(WINAPI *FLS_CALLBACK)(LPVOID);
IMPORT DWORD WINAPI FlsAlloc(FLS_CALLBACK callback);
IMPORT BOOL WINAPI FlsSetValue(DWORD index, LPVOID value);

#define ID(n) ((LPCSTR)(DWORD)(n))
#define JOBS 10

static const char *const names[JOBS] = {
    "handle", "file_name", "proc_address", "load_loaded", "load_table", "load_new", "free", "create", "fls", "exit",
};
static HANDLE go[JOBS];
static HANDLE done[JOBS];
static HANDLE threads[JOBS];
static DWORD results[JOBS];
static HANDLE created_ran;
static HINSTANCE extra;
static HANDLE fls_ran;
static DWORD fls_index;
static DWORD stage;

static DWORD WINAPI created(LPVOID parameter) {
    (void)parameter;
    SetEvent(created_ran);
    return 7;
}

static void WINAPI cleaned(LPVOID value) {
    (void)value;
    SetEvent(fls_ran);
}

static DWORD WINAPI job(LPVOID parameter) {
    DWORD at = (DWORD)parameter;
    char path[300];
    WaitForSingleObject(go[at], INFINITE);
    switch (at) {
    case 0:
        results[at] = GetModuleHandleA("dllbase.dll") == extra;
        break;
    case 1:
        results[at] = GetModuleFileNameA(extra, path, 300) != 0;
        break;
    case 2:
        results[at] = GetProcAddress(extra, "log_count") != NULL;
        break;
    case 3:
        results[at] = LoadLibraryA("lock\\dllbase.dll") == extra;
        break;
    case 4:
        results[at] = LoadLibraryA("kernel32.dll") != NULL;
        break;
    case 5:
        results[at] = LoadLibraryA("lock\\plugnone.dll") == NULL;
        break;
    case 6:
        results[at] = (DWORD)FreeLibrary(GetModuleHandleA("kernel32.dll"));
        break;
    case 7:
        CloseHandle(CreateThread(NULL, 0, created, NULL, 0, NULL));
        results[at] = 1;
        break;
    case 8:
        /* 値のある FLS の欄を持って終わる: 後始末の関数が錠を待つ前に呼ばれるか。 */
        results[at] = (DWORD)FlsSetValue(fls_index, (LPVOID)1);
        return at;
    default:
        results[at] = 1;
        return at;
    }
    SetEvent(done[at]);
    return at;
}

static void answer(const char *when, const char *name, DWORD value) {
    put(when);
    put(name);
    put("=");
    put_hex(value);
    put("\r\n");
}

void loaderlock_held(void) {
    SetEvent(go[stage]);
    answer("held.", names[stage], WaitForSingleObject(stage >= JOBS - 2 ? threads[stage] : done[stage], 200));
    if (stage == 7) {
        answer("held.", "created", WaitForSingleObject(created_ran, 200));
    }
    if (stage == 8) {
        answer("held.", "fls_cleaned", WaitForSingleObject(fls_ran, 200));
    }
}

static void write_resource(DWORD id, const char *name) {
    HANDLE info = FindResourceA(NULL, ID(id), ID(10));
    DWORD size = SizeofResource(NULL, info);
    DWORD written = 0;
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    WriteFile(file, LockResource(LoadResource(NULL, info)), size, &written, NULL);
    CloseHandle(file);
    answer("write.", name, written == size);
}

void entry(void) {
    char dir[300];
    DWORD len;
    DWORD i;
    HINSTANCE hold;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loaderlock: start\r\n");
    len = GetModuleFileNameA(NULL, dir, 300);
    while (len != 0 && dir[len - 1] != '\\') {
        len--;
    }
    dir[len] = 0;
    SetCurrentDirectoryA(dir);
    CreateDirectoryA("lock", NULL);
    write_resource(1, "lock\\plughold.dll");
    write_resource(2, "lock\\dllbase.dll");
    extra = LoadLibraryA("lock\\dllbase.dll");
    answer("extra", "", extra != NULL);
    fls_ran = CreateEventA(NULL, TRUE, FALSE, NULL);
    fls_index = FlsAlloc(cleaned);
    created_ran = CreateEventA(NULL, TRUE, FALSE, NULL);
    for (i = 0; i < JOBS; i++) {
        go[i] = CreateEventA(NULL, FALSE, FALSE, NULL);
        done[i] = CreateEventA(NULL, TRUE, FALSE, NULL);
        threads[i] = CreateThread(NULL, 0, job, (LPVOID)i, 0, NULL);
    }
    for (i = 0; i < JOBS; i++) {
        stage = i;
        hold = LoadLibraryA("lock\\plughold.dll");
        answer("after.", names[i], WaitForSingleObject(threads[i], INFINITE));
        answer("result.", names[i], results[i]);
        if (i == 7) {
            answer("after.", "created", WaitForSingleObject(created_ran, INFINITE));
        }
        answer("free.", names[i], (DWORD)FreeLibrary(hold));
    }
    put("loaderlock: exit\r\n");
    ExitProcess(42);
}
