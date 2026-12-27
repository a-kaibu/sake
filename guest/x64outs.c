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

typedef struct {
    DWORD length;
    void *descriptor;
    BOOL inherit;
} SECURITY_ATTRIBUTES64;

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
IMPORT HANDLE WINAPI CreateEventW(const SECURITY_ATTRIBUTES64 *security, BOOL manual, BOOL initial, const WCHAR16 *name);
IMPORT HANDLE WINAPI CreateMutexW(const SECURITY_ATTRIBUTES64 *security, BOOL owned, const WCHAR16 *name);
IMPORT HANDLE WINAPI CreateSemaphoreW(const SECURITY_ATTRIBUTES64 *security, LONG first, LONG most, const WCHAR16 *name);
IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, const SECURITY_ATTRIBUTES64 *security, DWORD size);
IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT void *WINAPI HeapAlloc(HANDLE heap, DWORD flags, QWORD size);
IMPORT void *WINAPI HeapReAlloc(HANDLE heap, DWORD flags, void *block, QWORD size);
IMPORT QWORD WINAPI HeapSize(HANDLE heap, DWORD flags, const void *block);
IMPORT BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, void *block);
IMPORT void *WINAPI GlobalAlloc(DWORD flags, QWORD size);
IMPORT QWORD WINAPI GlobalSize(void *handle);
IMPORT void *WINAPI VirtualAlloc(void *address, QWORD size, DWORD kind, DWORD protect);
IMPORT BOOL WINAPI VirtualProtect(void *address, QWORD size, DWORD protect, DWORD *old);
IMPORT BOOL WINAPI VirtualFree(void *address, QWORD size, DWORD kind);
IMPORT QWORD WINAPI SetThreadAffinityMask(HANDLE thread, QWORD mask);
IMPORT BOOL WINAPI SetProcessAffinityMask(HANDLE process, QWORD mask);
IMPORT BOOL WINAPI CryptAcquireContextW(QWORD *provider, const WCHAR16 *container, const WCHAR16 *name, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CryptCreateHash(QWORD provider, DWORD algorithm, QWORD key, DWORD flags, QWORD *hash);
IMPORT BOOL WINAPI CryptDestroyHash(QWORD hash);
IMPORT BOOL WINAPI CryptReleaseContext(QWORD provider, DWORD flags);
IMPORT LONG WINAPI BCryptCreateHash(HANDLE algorithm, HANDLE *hash, void *object, DWORD object_length, void *secret, DWORD secret_length, DWORD flags);
IMPORT DWORD WINAPI GetFullPathNameW(const WCHAR16 *name, DWORD size, WCHAR16 *buffer, WCHAR16 **file_part);
IMPORT DWORD WINAPI GetFullPathNameA(const char *name, DWORD size, char *buffer, char **file_part);
IMPORT DWORD WINAPI WaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD millis);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD code);

/* 書き戻し先の 8 バイトの形: 目印のまま、0、下の 4 バイトだけを書いた、8 バイトを書いた。 */
static void seen(const char *name, QWORD value) {
    const char *what = "written";
    if (value == MARK) {
        what = "kept";
    } else if (value == 0) {
        what = "zero";
    } else if ((value >> 32) == (MARK >> 32)) {
        what = "low";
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
    QWORD hash = MARK;
    line("bcrypt.hash.result", (DWORD)BCryptCreateHash((HANDLE)out, (HANDLE *)&hash, 0, 0, 0, 0, 0));
    seen("bcrypt.hash", hash);
}

/* ULONG_PTR の暗号のハンドルを書き戻す呼び出し。 */
static void crypt(void) {
    QWORD provider = MARK;
    line("crypt.type.result", (DWORD)CryptAcquireContextW(&provider, 0, 0, 0, 0xf0000000));
    line("crypt.type.error", GetLastError());
    seen("crypt.type", provider);
    line("crypt.flags.result", (DWORD)CryptAcquireContextW(&provider, 0, 0, 1, 0xf0000001));
    line("crypt.flags.error", GetLastError());
    seen("crypt.flags", provider);
    provider = MARK;
    line("crypt.open.result", (DWORD)CryptAcquireContextW(&provider, 0, 0, 1, 0xf0000000));
    seen("crypt.open", provider);
    QWORD hash = MARK;
    SetLastError(0);
    line("crypt.null.result", (DWORD)CryptCreateHash(0, 0x8003, 0, 0, &hash));
    line("crypt.null.error", GetLastError());
    seen("crypt.null", hash);
    hash = MARK;
    line("crypt.hash.result", (DWORD)CryptCreateHash(provider, 0x8003, 0, 0, &hash));
    seen("crypt.hash", hash);
    line("crypt.destroy", (DWORD)CryptDestroyHash(hash));
    line("crypt.release", (DWORD)CryptReleaseContext(provider, 0));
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

/* NULL でない属性を渡して作る (8 バイトの記述子の欄と、その後の継ぐ旗を読む)。 */
static void security(void) {
    SECURITY_ATTRIBUTES64 attributes = {sizeof(SECURITY_ATTRIBUTES64), 0, TRUE};
    line("security.event", CreateEventW(&attributes, 0, 0, 0) != 0);
    line("security.mutex", CreateMutexW(&attributes, 0, 0) != 0);
    line("security.semaphore", CreateSemaphoreW(&attributes, 0, 1, 0) != 0);
    QWORD read = MARK;
    QWORD write = MARK;
    line("security.pipe.result", (DWORD)CreatePipe((HANDLE *)&read, (HANDLE *)&write, &attributes, 0));
    seen("security.pipe.read", read);
    seen("security.pipe.write", write);
    attributes.inherit = 0;
    line("security.plain", CreateEventW(&attributes, 0, 0, 0) != 0);
}

/* SIZE_T と DWORD_PTR を受けて返す呼び出し。CPU は 4 つの機械で、他のビットの CPU は無い。 */
static void sizes(void) {
    HANDLE heap = GetProcessHeap();
    void *block = HeapAlloc(heap, 8, 100);
    line("heap.size", (DWORD)HeapSize(heap, 0, block));
    block = HeapReAlloc(heap, 8, block, 300);
    line("heap.resized", (DWORD)HeapSize(heap, 0, block));
    line("heap.free", (DWORD)HeapFree(heap, 0, block));
    line("global.size", (DWORD)GlobalSize(GlobalAlloc(0x40, 100)));
    void *pages = VirtualAlloc(0, 0x1000, 0x3000, 4);
    DWORD old = 0;
    line("virtual.protect", (DWORD)VirtualProtect(pages, 0x1000, 2, &old));
    line("virtual.old", old);
    line("virtual.free", (DWORD)VirtualFree(pages, 0, 0x8000));
    static const QWORD masks[] = {0x100000001ULL, 0x100000000ULL, 0x11, 0x10, 0xffffffffffffffffULL, 0x8000000000000002ULL};
    for (int at = 0; at < 6; at++) {
        SetLastError(0);
        line("thread.probe.result", (DWORD)SetThreadAffinityMask((HANDLE)(long long)-2, masks[at]));
        line("thread.probe.error", GetLastError());
        line("thread.probe.now", (DWORD)SetThreadAffinityMask((HANDLE)(long long)-2, 0xf));
    }
    SetLastError(0);
    line("process.high.result", (DWORD)SetProcessAffinityMask((HANDLE)(long long)-1, 0x100000001ULL));
    line("process.high.error", GetLastError());
}

/* LPWSTR* の書き戻し先と、幅で要素の大きさが違う HANDLE の並び。 */
static void names_and_waits(void) {
    static const WCHAR16 file[] = {'C', ':', '\\', 'a', '\\', 'b', '.', 't', 'x', 't', 0};
    static const WCHAR16 folder[] = {'C', ':', '\\', 'a', '\\', 0};
    WCHAR16 wide[64];
    char bytes[64];
    QWORD part = MARK;
    line("fullpath.w.result", GetFullPathNameW(file, 64, wide, (WCHAR16 **)&part));
    line("fullpath.w.offset", (DWORD)((WCHAR16 *)part - wide));
    part = MARK;
    line("fullpath.w.folder", GetFullPathNameW(folder, 64, wide, (WCHAR16 **)&part));
    seen("fullpath.w.folder.part", part);
    part = MARK;
    line("fullpath.w.small", GetFullPathNameW(file, 2, wide, (WCHAR16 **)&part));
    seen("fullpath.w.small.part", part);
    part = MARK;
    line("fullpath.a.result", GetFullPathNameA("C:\\a\\b.txt", 64, bytes, (char **)&part));
    line("fullpath.a.offset", (DWORD)((char *)part - bytes));
    part = MARK;
    line("fullpath.a.small", GetFullPathNameA("C:\\a\\b.txt", 2, bytes, (char **)&part));
    seen("fullpath.a.small.part", part);
    HANDLE events[2] = {CreateEventW(0, TRUE, 0, 0), CreateEventW(0, TRUE, TRUE, 0)};
    line("wait.any", WaitForMultipleObjects(2, events, 0, 0));
    line("wait.all", WaitForMultipleObjects(2, events, TRUE, 0));
    events[1] = (HANDLE)0x1234;
    SetLastError(0);
    line("wait.invalid", WaitForMultipleObjects(2, events, 0, 0));
    line("wait.invalid.error", GetLastError());
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    registry();
    token();
    duplicate();
    algorithm();
    crypt();
    module();
    affinity();
    description();
    security();
    sizes();
    names_and_waits();
    ExitProcess(42);
}
