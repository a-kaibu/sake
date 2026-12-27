/*
 * x64 の書き戻し先: ハンドル・大きさ・番地を書き戻す関数が、成功と失敗で書き戻し先の 8 バイトをどうするか。書き戻し先に目印を置いて呼び、
 * 呼んだ後の 8 バイトを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、実行のたびに変わる値 (ハンドル、番地) を
 * 含めない (成功した書き戻し先は、0 か、目印のままか、それ以外かだけを書く)。
 */
#include "out.h"

typedef unsigned long long QWORD;
typedef unsigned short WCHAR16;
typedef void *HKEY;

#define MARK 0x5a5a5a5a5a5a5a5aULL
#define HKCU ((HKEY)(long long)(int)0x80000001)

IMPORT LONG WINAPI RegOpenKeyExA(HKEY key, const char *name, DWORD options, DWORD access, HKEY *out);
IMPORT LONG WINAPI RegOpenKeyExW(HKEY key, const WCHAR16 *name, DWORD options, DWORD access, HKEY *out);
IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *out);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from, HANDLE source, HANDLE to, HANDLE *out, DWORD access, BOOL inherit, DWORD options);
IMPORT LONG WINAPI BCryptOpenAlgorithmProvider(HANDLE *out, const WCHAR16 *algorithm, const WCHAR16 *provider, DWORD flags);
IMPORT BOOL WINAPI GetModuleHandleExW(DWORD flags, const WCHAR16 *name, HANDLE *out);
IMPORT BOOL WINAPI GetProcessAffinityMask(HANDLE process, QWORD *mask, QWORD *system);
IMPORT LONG WINAPI GetThreadDescription(HANDLE thread, WCHAR16 **out);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD code);

/* 書き戻し先の 8 バイトの形: 目印のまま、0、下だけ書いて上は目印、下だけ書いて上は 0、それ以外。 */
static void seen(const char *name, QWORD value) {
    const char *what = "other";
    if (value == MARK) {
        what = "kept";
    } else if (value == 0) {
        what = "zero";
    } else if ((value >> 32) == (MARK >> 32)) {
        what = (DWORD)value == 0 ? "low-zero" : "low";
    } else if ((value >> 32) == 0) {
        what = "high-zero";
    } else if ((value >> 32) == 0xffffffffu) {
        what = "high-ones";
    }
    put(name);
    put("=");
    put(what);
    put("\r\n");
}

static void registry(void) {
    static const WCHAR16 missing_w[] = {'S', 'o', 'f', 't', 'w', 'a', 'r', 'e', '\\', 's', 'a', 'k', 'e', '-', 'm', 'i', 's', 's', 0};
    static const WCHAR16 software_w[] = {'S', 'o', 'f', 't', 'w', 'a', 'r', 'e', 0};
    QWORD out = MARK;
    line("reg.missing.w.result", (DWORD)RegOpenKeyExW(HKCU, missing_w, 0, 0x20019, (HKEY *)&out));
    seen("reg.missing.w", out);
    out = MARK;
    line("reg.missing.a.result", (DWORD)RegOpenKeyExA(HKCU, "Software\\sake-miss", 0, 0x20019, (HKEY *)&out));
    seen("reg.missing.a", out);
    out = MARK;
    line("reg.slash.result", (DWORD)RegOpenKeyExA(HKCU, "\\Software", 0, 0x20019, (HKEY *)&out));
    seen("reg.slash", out);
    out = MARK;
    line("reg.found.result", (DWORD)RegOpenKeyExW(HKCU, software_w, 0, 0x20019, (HKEY *)&out));
    seen("reg.found", out);
}

static void token(void) {
    QWORD out = MARK;
    SetLastError(0);
    line("token.null.result", (DWORD)OpenProcessToken(0, 8, (HANDLE *)&out));
    line("token.null.error", GetLastError());
    seen("token.null", out);
    out = MARK;
    line("token.self.result", (DWORD)OpenProcessToken((HANDLE)(long long)-1, 8, (HANDLE *)&out));
    seen("token.self", out);
}

static void duplicate(void) {
    HANDLE self = (HANDLE)(long long)-1;
    QWORD out = MARK;
    SetLastError(0);
    line("duplicate.null.result", (DWORD)DuplicateHandle(self, 0, self, (HANDLE *)&out, 0, 0, 2));
    line("duplicate.null.error", GetLastError());
    seen("duplicate.null", out);
    out = MARK;
    line("duplicate.self.result", (DWORD)DuplicateHandle(self, self, self, (HANDLE *)&out, 0, 0, 2));
    seen("duplicate.self", out);
}

static void algorithm(void) {
    static const WCHAR16 sha256[] = {'S', 'H', 'A', '2', '5', '6', 0};
    QWORD out = MARK;
    line("bcrypt.found.result", (DWORD)BCryptOpenAlgorithmProvider((HANDLE *)&out, sha256, 0, 0));
    seen("bcrypt.found", out);
}

static void module(void) {
    static const WCHAR16 missing[] = {'n', 'o', 's', 'u', 'c', 'h', '.', 'd', 'l', 'l', 0};
    static const WCHAR16 kernel32[] = {'k', 'e', 'r', 'n', 'e', 'l', '3', '2', '.', 'd', 'l', 'l', 0};
    QWORD out = MARK;
    SetLastError(0);
    line("module.missing.result", (DWORD)GetModuleHandleExW(2, missing, (HANDLE *)&out));
    line("module.missing.error", GetLastError());
    seen("module.missing", out);
    out = MARK;
    line("module.found.result", (DWORD)GetModuleHandleExW(2, kernel32, (HANDLE *)&out));
    seen("module.found", out);
}

static void affinity(void) {
    QWORD mask = MARK;
    QWORD system = MARK;
    SetLastError(0);
    line("affinity.null.result", (DWORD)GetProcessAffinityMask(0, &mask, &system));
    line("affinity.null.error", GetLastError());
    seen("affinity.null.mask", mask);
    seen("affinity.null.system", system);
    mask = MARK;
    system = MARK;
    line("affinity.self.result", (DWORD)GetProcessAffinityMask((HANDLE)(long long)-1, &mask, &system));
    seen("affinity.self.mask", mask);
    seen("affinity.self.system", system);
}

static void description(void) {
    QWORD out = MARK;
    line("description.null.result", (DWORD)GetThreadDescription(0, (WCHAR16 **)&out));
    seen("description.null", out);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    registry();
    token();
    duplicate();
    algorithm();
    module();
    affinity();
    description();
    ExitProcess(42);
}
