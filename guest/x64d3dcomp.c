/*
 * x64 の D3DPreprocess・D3DCompile・D3DCompile2・D3DCompileFromFile。マクロの表 (項が 16 バイト) と呼び手の ID3DInclude、
 * 標準の取り込みを通す。出力先は 0xDD で埋め、書いた幅が分かるように上の 4 バイトが残ったかを出す。番地そのものは出さない。
 */
#include "out.h"

typedef unsigned short WIDE;
typedef unsigned long long SIZE64;
IMPORT BOOL WINAPI DeleteFileA(const char *name);
IMPORT DWORD WINAPI D3DPreprocess(const void *source, SIZE64 size, const char *name, const void *defines, void *include, void **code, void **errors);
IMPORT DWORD WINAPI D3DCompile(const void *source, SIZE64 size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD effect, void **code, void **errors);
IMPORT DWORD WINAPI D3DCompile2(const void *source, SIZE64 size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD effect, DWORD secondary, const void *data, SIZE64 data_size, void **code, void **errors);
IMPORT DWORD WINAPI D3DCompileFromFile(const WIDE *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD effect, void **code, void **errors);

typedef DWORD(WINAPI *COUNT)(void *self);
typedef SIZE64(WINAPI *SIZE)(void *self);
typedef unsigned char *(WINAPI *POINTER)(void *self);
#define SLOT(type, object, slot) ((type)(*(void ***)(object))[slot])

typedef struct {
    const char *name, *definition;
} MACRO;

static const MACRO MACROS[] = {{"RED", "float4(1,0,0,1)"}, {"ZED", "3"}, {NULL, NULL}};
static const char HEADER[] = "#define SCALE 1\r\n";

static const char *opened;
static DWORD opens, closes;

static DWORD WINAPI open(void *self, DWORD type, const char *name, const void *parent, const void **data, DWORD *bytes) {
    (void)self;
    line(" open.type", type);
    put(" open.name=");
    put(name);
    put("\r\n");
    line(" open.parent", parent == NULL ? 0u : (parent == (const void *)opened ? 1u : 2u));
    if (name[0] == 'n') {
        return 0x80004005u;
    }
    opened = HEADER;
    *data = HEADER;
    *bytes = sizeof HEADER - 1;
    opens++;
    return 0;
}

static DWORD WINAPI close(void *self, const void *data) {
    (void)self;
    line(" close.same", data == (const void *)HEADER);
    closes++;
    return 0;
}

static void *vtable[] = {(void *)open, (void *)close};
static void *handler[] = {vtable};

static SIZE64 code_slot, error_slot;

static void **code(void) {
    code_slot = 0xddddddddddddddddULL;
    return (void **)&code_slot;
}

static void **errors(void) {
    error_slot = 0xddddddddddddddddULL;
    SetLastError(1234);
    return (void **)&error_slot;
}

static void blob(const char *name, SIZE64 slot, BOOL text) {
    void *object = (void *)slot;
    SIZE64 size, i;
    const unsigned char *bytes;
    put(name);
    if (slot == 0xddddddddddddddddULL) {
        put(" kept\r\n");
        return;
    }
    if (slot == 0) {
        put(" null\r\n");
        return;
    }
    put(" high_untouched=");
    put_hex((DWORD)(slot >> 32) == 0xddddddddu);
    size = SLOT(SIZE, object, 4)(object);
    bytes = SLOT(POINTER, object, 3)(object);
    put(" size=");
    put_hex((DWORD)size);
    put("\r\n");
    if (text) {
        DWORD written = 0;
        WriteFile(out, bytes, (DWORD)(size == 0 ? 0 : size - 1), &written, NULL);
        put("\r\n");
    } else {
        for (i = 0; i < size; i++) {
            put(" ");
            put_hex(bytes[i]);
        }
        put("\r\n");
    }
    line("  release", SLOT(COUNT, object, 2)(object));
}

static void answer(const char *name, DWORD value, BOOL text) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    blob("  code", code_slot, text);
    blob("  errors", error_slot, TRUE);
}

static const char PRE[] = "#include \"a.h\"\r\nint x = SCALE + ZED;\r\n#include <none.h>\r\n";
static const char PIXEL[] = "#include \"a.h\"\r\nfloat4 main() : SV_Target { return RED * SCALE; }\r\n";
static const char BROKEN[] = "float4 main() : SV_Target { return oops; }\r\n";

void entry(void) {
    void **c;
    void **e;
    HANDLE file;
    DWORD written;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64d3dcomp: start\r\n");

    c = code();
    e = errors();
    answer("pre", D3DPreprocess(PRE, sizeof PRE - 1, "C:\\src\\pre.hlsl", MACROS, handler, c, e), TRUE);
    c = code();
    e = errors();
    answer("compile", D3DCompile(PIXEL, sizeof PIXEL - 1, "C:\\src\\pixel.hlsl", MACROS, handler, "main", "ps_4_0", 0, 0, c, e), FALSE);
    c = code();
    e = errors();
    answer("compile.broken", D3DCompile(BROKEN, sizeof BROKEN - 1, "C:\\src\\broken.hlsl", NULL, NULL, "main", "ps_4_0", 0, 0, c, e), FALSE);
    c = code();
    e = errors();
    answer("compile.library", D3DCompile(BROKEN, sizeof BROKEN - 1, "C:\\src\\broken.hlsl", NULL, NULL, "main", "lib_5_0", 0, 0, c, e), FALSE);
    c = code();
    e = errors();
    answer("compile2.flags", D3DCompile2(BROKEN, sizeof BROKEN - 1, "x", NULL, NULL, "main", "ps_4_0", 0, 0, 8, NULL, 0, c, e), FALSE);

    file = CreateFileA("a.h", 0x40000000, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, HEADER, sizeof HEADER - 1, &written, NULL);
    CloseHandle(file);
    file = CreateFileA("x64d3dcomp.hlsl", 0x40000000, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, PIXEL, sizeof PIXEL - 1, &written, NULL);
    CloseHandle(file);
    c = code();
    e = errors();
    answer("file", D3DCompileFromFile((const WIDE *)L"x64d3dcomp.hlsl", MACROS, (void *)1, "main", "ps_4_0", 0, 0, c, e), FALSE);
    DeleteFileA("a.h");
    DeleteFileA("x64d3dcomp.hlsl");

    line("opens", opens);
    line("closes", closes);
    put("x64d3dcomp: end\r\n");
    ExitProcess(42);
}
