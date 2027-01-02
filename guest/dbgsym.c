/*
 * dbghelp の始めと終わり・options・番地のモジュール・読み込んだモジュールの列挙。
 */
#include "out.h"

IMPORT BOOL WINAPI SymInitialize(HANDLE process, LPCSTR path, BOOL invade);
IMPORT BOOL WINAPI SymCleanup(HANDLE process);
IMPORT DWORD WINAPI SymSetOptions(DWORD options);
IMPORT DWORD WINAPI SymGetOptions(void);
IMPORT unsigned long long WINAPI SymGetModuleBase64(HANDLE process, unsigned long long address);
IMPORT BOOL WINAPI EnumerateLoadedModules64(HANDLE process, BOOL(WINAPI *callback)(LPCSTR name, unsigned long long base, DWORD size, LPVOID context), LPVOID context);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void answered(const char *label, DWORD answer, DWORD error) {
    put(label);
    number("answer", answer);
    number("error", error);
    put("\r\n");
}

static void based(const char *label, HANDLE process, unsigned long long address, HANDLE expected) {
    unsigned long long base;
    SetLastError(0xdeadbeef);
    base = SymGetModuleBase64(process, address);
    put(label);
    number("matches", base == (unsigned long long)(SIZE_T)expected);
    number("zero", base == 0);
    number("error", GetLastError());
    put("\r\n");
}

static int counted;

static BOOL WINAPI module_seen(LPCSTR name, unsigned long long base, DWORD size, LPVOID context) {
    (void)name;
    if (counted == 0) {
        put("first");
        number("is_exe", base == (unsigned long long)(SIZE_T)GetModuleHandleA(0));
        number("sized", size != 0);
        number("context", context == (LPVOID)0x1234);
        put("\r\n");
    }
    counted++;
    return *(int *)&counted < 2;
}

void entry(void) {
    HANDLE self;
    HANDLE exe, ntdll;
    DWORD r;
    out = GetStdHandle((DWORD)-11);
    self = GetCurrentProcess();
    exe = GetModuleHandleA(0);
    ntdll = GetModuleHandleA("ntdll.dll");

    answered("options.start", SymGetOptions(), 0);
    answered("options.set", SymSetOptions(0x212), 0);
    answered("options.got", SymGetOptions(), 0);
    answered("options.zero", SymSetOptions(0), 0);

    based("before.init", self, (unsigned long long)(SIZE_T)entry, exe);
    SetLastError(0xdeadbeef);
    r = SymInitialize(self, 0, TRUE);
    answered("init", r, GetLastError());
    SetLastError(0xdeadbeef);
    r = SymInitialize(self, 0, TRUE);
    answered("init.twice", r, GetLastError());
    based("base.exe", self, (unsigned long long)(SIZE_T)entry, exe);
    based("base.exe.header", self, (unsigned long long)(SIZE_T)exe, exe);
    based("base.ntdll", self, (unsigned long long)(SIZE_T)ntdll + 0x1000, ntdll);
    based("base.low", self, 0x10, exe);
    based("base.stack", self, (unsigned long long)(SIZE_T)&r, exe);
    SetLastError(0xdeadbeef);
    r = (DWORD)EnumerateLoadedModules64(self, module_seen, (LPVOID)0x1234);
    answered("enum", r, GetLastError());
    answered("enum.calls", (DWORD)counted, 0);
    SetLastError(0xdeadbeef);
    r = SymCleanup(self);
    answered("cleanup", r, GetLastError());
    SetLastError(0xdeadbeef);
    r = SymCleanup(self);
    answered("cleanup.twice", r, GetLastError());
    based("after.cleanup", self, (unsigned long long)(SIZE_T)entry, exe);
    answered("init.nomodules", (DWORD)SymInitialize(self, 0, FALSE), 0);
    based("nomodules", self, (unsigned long long)(SIZE_T)entry, exe);
    SymCleanup(self);
    put("dbgsym: end\r\n");
    ExitProcess(42);
}
