/*
 * dbghelp の SymLoadModule64 と SymGetModuleInfo64。
 * 実行ファイルは marker_one を export する。
 */
#include "out.h"

typedef unsigned long long U64;

typedef struct {
    DWORD size;
    U64 base;
    DWORD image_size;
    DWORD time;
    DWORD checksum;
    DWORD symbols;
    DWORD type;
    char module[32];
    char image[256];
    char loaded[256];
    char pdb[256];
    DWORD cv_sig;
    char cv_data[780];
    DWORD pdb_sig;
    unsigned char guid[16];
    DWORD age;
    DWORD pdb_unmatched;
    DWORD dbg_unmatched;
    DWORD lines;
    DWORD globals;
    DWORD types;
    DWORD indexed;
    DWORD publics;
    DWORD machine;
    DWORD reserved;
} MODULE64;

IMPORT BOOL WINAPI SymInitialize(HANDLE process, LPCSTR path, BOOL invade);
IMPORT BOOL WINAPI SymCleanup(HANDLE process);
IMPORT U64 WINAPI SymLoadModule64(HANDLE process, HANDLE file, LPCSTR image, LPCSTR module, U64 base, DWORD size);
IMPORT BOOL WINAPI SymGetModuleInfo64(HANDLE process, U64 address, MODULE64 *info);
IMPORT U64 WINAPI SymGetModuleBase64(HANDLE process, U64 address);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

void marker_one(void) {
    put("");
}

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 末尾のファイル名と、道の有無。 */
static void shape(const char *label, const char *text) {
    const char *base = text, *p;
    int path = 0;
    char lower[280];
    unsigned i;
    for (p = text; *p; p++)
        if (*p == '\\') base = p + 1, path = 1;
    for (i = 0; base[i] && i < sizeof lower - 1; i++) lower[i] = (char)(base[i] >= 'A' && base[i] <= 'Z' ? base[i] + 32 : base[i]);
    lower[i] = 0;
    put(" ");
    put(label);
    put(".path=");
    put_hex((DWORD)path);
    put(" ");
    put(label);
    put("=");
    put(lower);
}

static MODULE64 info;

static DWORD header(const unsigned char *base, DWORD at) {
    const unsigned char *pe = base + *(const DWORD *)(base + 0x3C);
    return *(const DWORD *)(pe + at);
}

static void asked(const char *label, HANDLE process, U64 address, DWORD size) {
    const unsigned char *exe = (const unsigned char *)GetModuleHandleA(0);
    unsigned i;
    BOOL r;
    for (i = 0; i < sizeof info; i++) ((unsigned char *)&info)[i] = 0x2a;
    info.size = size;
    SetLastError(0xdeadbeef);
    r = SymGetModuleInfo64(process, address, &info);
    put(label);
    number("answer", (DWORD)r);
    number("error", GetLastError());
    if (r) {
        number("size", info.size);
        number("base", info.base == (SIZE_T)exe);
        number("image_size", info.image_size == header(exe, 0x50));
        number("time", info.time == header(exe, 8));
        number("checksum", info.checksum == header(exe, 0x58));
        number("symbols", info.symbols);
        number("type", info.type);
        shape("module", info.module);
        shape("image", info.image);
        shape("loaded", info.loaded);
        shape("pdb", info.pdb);
        number("cv_sig", info.cv_sig);
        shape("cv", info.cv_data);
        number("pdb_sig", info.pdb_sig);
        number("guid", info.guid[0] | info.guid[15]);
        number("age", info.age);
        number("pdb_unmatched", info.pdb_unmatched);
        number("dbg_unmatched", info.dbg_unmatched);
        number("lines", info.lines);
        number("globals", info.globals);
        number("types", info.types);
        number("indexed", info.indexed);
        number("publics", info.publics);
        number("machine", info.machine);
        number("reserved", info.reserved);
    }
    put("\r\n");
}

static void loaded(const char *label, HANDLE process, const char *image, const char *module, U64 base, DWORD size) {
    U64 r;
    SetLastError(0xdeadbeef);
    r = SymLoadModule64(process, 0, image, module, base, size);
    put(label);
    number("answer", r == (SIZE_T)GetModuleHandleA(0) ? 1 : (DWORD)r);
    number("error", GetLastError());
    put("\r\n");
}

void entry(void) {
    static char name[280];
    HANDLE self, exe;
    U64 base, inside;
    out = GetStdHandle((DWORD)-11);
    self = GetCurrentProcess();
    exe = GetModuleHandleA(0);
    base = (SIZE_T)exe;
    inside = (SIZE_T)marker_one;
    GetModuleFileNameA(exe, name, sizeof name);

    asked("before", self, inside, sizeof info);
    loaded("before.load", self, name, 0, base, 0);
    SymInitialize(self, 0, FALSE);
    asked("empty", self, inside, sizeof info);
    loaded("load", self, name, 0, base, 0);
    asked("one", self, inside, sizeof info);
    asked("base", self, base, sizeof info);
    asked("outside", self, 0x1000, sizeof info);
    asked("size.zero", self, inside, 0);
    asked("size.old", self, inside, 576);
    asked("size.mid", self, inside, 1672);
    asked("size.big", self, inside, sizeof info + 8);
    loaded("again", self, name, 0, base, 0);
    loaded("zero.base", self, name, 0, 0, 0);
    SymCleanup(self);
    SymInitialize(self, 0, FALSE);
    loaded("named", self, name, "renamed", base, 0);
    asked("named.info", self, inside, sizeof info);
    SymCleanup(self);
    SymInitialize(self, 0, TRUE);
    loaded("invaded", self, name, 0, base, 0);
    asked("invaded.info", self, inside, sizeof info);
    SymCleanup(self);
    SymInitialize(self, 0, FALSE);
    loaded("missing", self, "C:\\nothing\\missing.dll", 0, 0x10000000, 0x2000);
    SetLastError(0xdeadbeef);
    put("missing.base");
    number("answer", SymGetModuleBase64(self, 0x10000010) == 0x10000000);
    number("error", GetLastError());
    put("\r\ndbgmodinfo: end\r\n");
    SymCleanup(self);
    ExitProcess(42);
}
