/*
 * 小さな問い合わせの関数: WOW64 のファイルの置き換え、HeapQueryInformation、再起動の登録、ジョブ、パッケージの名前、
 * GetComputerNameExA、GetThreadGroupAffinity、RaiseFailFastException。
 *
 * 一行は `名前.番号=答え error=最後のエラー (前に 1234)` と書かれた値。引数に `die` を付けて起こした子は
 * RaiseFailFastException で終わる。
 */
#include "out.h"

typedef unsigned short WCHAR16;

IMPORT BOOL WINAPI Wow64DisableWow64FsRedirection(void **old);
IMPORT BOOL WINAPI Wow64RevertWow64FsRedirection(void *old);
IMPORT BOOL WINAPI Wow64EnableWow64FsRedirection(BOOL enable);
IMPORT BOOL WINAPI HeapSetInformation(HANDLE heap, DWORD class_, void *information, DWORD length);
IMPORT BOOL WINAPI HeapQueryInformation(HANDLE heap, DWORD class_, void *information, DWORD length, DWORD *needed);
IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT HANDLE WINAPI HeapCreate(DWORD options, DWORD initial, DWORD maximum);
IMPORT long WINAPI RegisterApplicationRestart(const WCHAR16 *command, DWORD flags);
IMPORT long WINAPI UnregisterApplicationRestart(void);
IMPORT long WINAPI GetApplicationRestartSettings(HANDLE process, WCHAR16 *command, DWORD *size, DWORD *flags);
IMPORT BOOL WINAPI IsProcessInJob(HANDLE process, HANDLE job, BOOL *result);
IMPORT long WINAPI GetCurrentPackageFamilyName(DWORD *length, WCHAR16 *name);
IMPORT BOOL WINAPI GetComputerNameExA(DWORD format, char *name, DWORD *size);
IMPORT BOOL WINAPI GetThreadGroupAffinity(HANDLE thread, void *affinity);
IMPORT DWORD WINAPI SetThreadAffinityMask(HANDLE thread, DWORD mask);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT void WINAPI RaiseFailFastException(const void *record, const void *context, DWORD flags);
IMPORT LPCSTR WINAPI GetCommandLineA(void);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT BOOL WINAPI CreateProcessA(const char *application, char *command, void *process, void *thread, BOOL inherit, DWORD flags, void *environment, const char *directory, void *startup, void *information);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);

#define MARK 1234u

static void head(const char *name, DWORD index, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put(".");
    put_hex(index);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
}

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void end(void) {
    put("\r\n");
    SetLastError(MARK);
}

static void wow64(void) {
    void *old = (void *)0x5555;
    BOOL got;
    SetLastError(MARK);
    got = Wow64DisableWow64FsRedirection(&old);
    head("disable", 0, (DWORD)got);
    field("old", (DWORD)old);
    end();
    old = (void *)0x5555;
    got = Wow64DisableWow64FsRedirection(&old);
    head("disable", 1, (DWORD)got);
    field("old", (DWORD)old);
    end();
    got = Wow64RevertWow64FsRedirection(old);
    head("revert", 0, (DWORD)got);
    end();
    got = Wow64RevertWow64FsRedirection(NULL);
    head("revert", 1, (DWORD)got);
    end();
    got = Wow64DisableWow64FsRedirection(NULL);
    head("disable", 2, (DWORD)got);
    end();
    got = Wow64EnableWow64FsRedirection(0);
    head("enable", 0, (DWORD)got);
    end();
    got = Wow64EnableWow64FsRedirection(1);
    head("enable", 1, (DWORD)got);
    end();
}

static void heap_query(DWORD index, HANDLE heap, DWORD class_, DWORD length, int counted) {
    DWORD value[4] = {0x55555555u, 0x55555555u, 0x55555555u, 0x55555555u};
    DWORD needed = 0x77u;
    BOOL got;
    SetLastError(MARK);
    got = HeapQueryInformation(heap, class_, value, length, counted ? &needed : NULL);
    head("heap", index, (DWORD)got);
    field("value", value[0]);
    field("needed", needed);
    end();
}

static void heaps(void) {
    HANDLE own = HeapCreate(0, 0, 0);
    HANDLE serial = HeapCreate(1, 0, 0);
    HANDLE fixed = HeapCreate(0, 0x1000, 0x10000);
    heap_query(0, GetProcessHeap(), 0, 4, 1);
    heap_query(1, own, 0, 4, 1);
    heap_query(2, serial, 0, 4, 1);
    heap_query(3, fixed, 0, 4, 1);
    heap_query(4, GetProcessHeap(), 0, 16, 1);
    heap_query(5, GetProcessHeap(), 0, 0, 1);
    heap_query(6, GetProcessHeap(), 0, 2, 1);
    heap_query(7, GetProcessHeap(), 0, 4, 0);
    {
        HANDLE made[3] = {own, serial, fixed};
        DWORD two = 2, i;
        for (i = 0; i < 3; i++) {
            BOOL got;
            SetLastError(MARK);
            got = HeapSetInformation(made[i], 0, &two, 4);
            head("lfh", i, (DWORD)got);
            end();
            heap_query(8 + i, made[i], 0, 4, 1);
        }
    }
}

static void restart(void) {
    static const WCHAR16 command[] = {'-', 'r', 0};
    static WCHAR16 buffer[64];
    DWORD size, flags, i;
    long got;
    static const DWORD rooms[] = {0u, 2u, 3u, 64u};
    SetLastError(MARK);
    size = 64;
    flags = 0x55u;
    got = GetApplicationRestartSettings(GetCurrentProcess(), buffer, &size, &flags);
    head("settings", 0, (DWORD)got);
    field("size", size);
    field("flags", flags);
    end();
    got = RegisterApplicationRestart(command, 3);
    head("register", 0, (DWORD)got);
    end();
    for (i = 0; i < 4; i++) {
        size = rooms[i];
        flags = 0x55u;
        buffer[0] = 0x5555;
        got = GetApplicationRestartSettings(GetCurrentProcess(), i == 0 ? NULL : buffer, &size, &flags);
        head("settings", 1 + i, (DWORD)got);
        field("size", size);
        field("flags", flags);
        field("first", buffer[0]);
        end();
    }
    got = RegisterApplicationRestart(NULL, 0);
    head("register", 1, (DWORD)got);
    end();
    size = 64;
    got = GetApplicationRestartSettings(GetCurrentProcess(), buffer, &size, &flags);
    head("settings", 5, (DWORD)got);
    field("size", size);
    field("flags", flags);
    end();
    got = RegisterApplicationRestart(command, 0x10u);
    head("register", 2, (DWORD)got);
    end();
    got = UnregisterApplicationRestart();
    head("unregister", 0, (DWORD)got);
    end();
    got = UnregisterApplicationRestart();
    head("unregister", 1, (DWORD)got);
    end();
    size = 64;
    got = GetApplicationRestartSettings(GetCurrentProcess(), buffer, &size, &flags);
    head("settings", 6, (DWORD)got);
    end();
}

static void queries(void) {
    BOOL in_job = 0x55, got;
    DWORD length = 64, size;
    static WCHAR16 family[64];
    static char name[64];
    DWORD affinity[4];
    long status;
    DWORD i;
    SetLastError(MARK);
    got = IsProcessInJob(GetCurrentProcess(), NULL, &in_job);
    head("job", 0, (DWORD)got);
    field("written", in_job != 0x55);
    end();
    got = IsProcessInJob((HANDLE)0x1234, NULL, &in_job);
    head("job", 1, (DWORD)got);
    end();
    status = GetCurrentPackageFamilyName(&length, family);
    head("family", 0, (DWORD)status);
    field("length", length);
    end();
    for (i = 0; i < 8; i++) {
        size = 64;
        name[0] = 0x55;
        got = GetComputerNameExA(i, name, &size);
        head("computer", i, (DWORD)got);
        {
            DWORD n = 0;
            while (got && n < 63 && name[n] != 0) {
                n++;
            }
            field("counted", got && n == size);
        }
        field("empty", name[0] == 0);
        end();
    }
    size = 0;
    got = GetComputerNameExA(0, NULL, &size);
    head("computer", 8, (DWORD)got);
    field("room", size > 1);
    end();
    got = GetComputerNameExA(9, name, &size);
    head("computer", 9, (DWORD)got);
    end();
    for (i = 0; i < 4; i++) {
        affinity[i] = 0x55555555u;
    }
    got = GetThreadGroupAffinity(GetCurrentThread(), affinity);
    head("group", 0, (DWORD)got);
    field("group", affinity[1]);
    field("rest", affinity[2]);
    end();
    SetThreadAffinityMask(GetCurrentThread(), 1);
    got = GetThreadGroupAffinity(GetCurrentThread(), affinity);
    head("group", 1, (DWORD)got);
    field("mask", affinity[0]);
    end();
    got = GetThreadGroupAffinity((HANDLE)0x1234, affinity);
    head("group", 2, (DWORD)got);
    end();
}

static void failfast(DWORD index, const char *mode) {
    static char command[320];
    char module[260];
    DWORD startup[17], information[4], code = 0x55u;
    DWORD i, at = 0;
    BOOL got;
    GetModuleFileNameA(NULL, module, 260);
    command[at++] = '"';
    for (i = 0; module[i] != 0; i++) {
        command[at++] = module[i];
    }
    command[at++] = '"';
    command[at++] = ' ';
    for (i = 0; mode[i] != 0; i++) {
        command[at++] = mode[i];
    }
    command[at] = 0;
    for (i = 0; i < 17; i++) {
        startup[i] = 0;
    }
    startup[0] = 68;
    SetLastError(MARK);
    got = CreateProcessA(NULL, command, NULL, NULL, 1, 0, NULL, NULL, startup, information);
    if (got) {
        WaitForSingleObject((HANDLE)information[0], 60000u);
        GetExitCodeProcess((HANDLE)information[0], &code);
    }
    put("failfast.");
    put_hex(index);
    field("started", (DWORD)got);
    field("code", code);
    put("\r\n");
}

static void die(char mode) {
    DWORD record[20];
    DWORD i;
    for (i = 0; i < 20; i++) {
        record[i] = 0;
    }
    record[0] = 0xE0000007u;
    RaiseFailFastException(mode == '2' ? record : NULL, NULL, 0);
    ExitProcess(7);
}

void entry(void) {
    LPCSTR line_ = GetCommandLineA();
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; line_[i] != 0; i++) {
        if (line_[i] == 'd' && line_[i + 1] == 'i' && line_[i + 2] == 'e') {
            die(line_[i + 3]);
        }
    }
    put("miscq: start\r\n");
    SetLastError(MARK);
    wow64();
    heaps();
    restart();
    queries();
    failfast(0, "die1");
    failfast(1, "die2");
    ExitProcess(42);
}
