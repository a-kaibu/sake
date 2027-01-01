/*
 * x64 の d3dcompiler_47.dll の入れ物の部品の関数と ID3DBlob の方法。出力先は 0xDD で埋め、書いた幅が分かるように上の
 * 4 バイトが残ったかを出す。番地そのものは出さない。
 */
#include "dxbc.h"

IMPORT DWORD WINAPI D3DCreateBlob(unsigned long long size, void **blob);
IMPORT DWORD WINAPI D3DGetBlobPart(const void *data, unsigned long long size, DWORD part, DWORD flags, void **blob);
IMPORT DWORD WINAPI D3DSetBlobPart(const void *data, unsigned long long size, DWORD part, DWORD flags, const void *content, unsigned long long content_size, void **blob);
IMPORT DWORD WINAPI D3DGetInputSignatureBlob(const void *data, unsigned long long size, void **blob);
IMPORT DWORD WINAPI D3DGetOutputSignatureBlob(const void *data, unsigned long long size, void **blob);
IMPORT DWORD WINAPI D3DGetInputAndOutputSignatureBlob(const void *data, unsigned long long size, void **blob);
IMPORT DWORD WINAPI D3DGetDebugInfo(const void *data, unsigned long long size, void **blob);
IMPORT DWORD WINAPI D3DStripShader(const void *data, unsigned long long size, DWORD flags, void **blob);

typedef DWORD(WINAPI *COUNT)(void *self);
typedef unsigned long long(WINAPI *SIZE)(void *self);
typedef unsigned char *(WINAPI *POINTER)(void *self);
typedef DWORD(WINAPI *QUERY)(void *self, const void *iid, void **found);

#define SLOT(type, object, slot) ((type)(*(void ***)(object))[slot])

static const DWORD UNKNOWN[4] = {0, 0, 0x000000C0u, 0x46000000u};
static const DWORD BLOB[4] = {0x8BA5FB08u, 0x40E25195u, 0x980D58ACu, 0x02013A9Cu};
static const DWORD OTHER[4] = {0x12345678u, 0x9ABCDEF0u, 0x11223344u, 0x55667788u};

static unsigned long long slot;
static DWORD box[64];

static void **fill(void) {
    slot = 0xddddddddddddddddULL;
    SetLastError(1234);
    return (void **)&slot;
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    if (slot == 0xddddddddddddddddULL) {
        put(" kept");
    } else if (slot == 0) {
        put(" null");
    } else {
        put(" high_untouched=");
        put_hex((DWORD)(slot >> 32) == 0xddddddddu);
    }
    put("\r\n");
}

/* 出力先の ID3DBlob の大きさと中身を書いて放す。 */
static void show(void) {
    void *blob = (void *)slot;
    unsigned long long size, i;
    const unsigned char *bytes;
    if (slot == 0 || slot == 0xddddddddddddddddULL) {
        return;
    }
    size = SLOT(SIZE, blob, 4)(blob);
    bytes = SLOT(POINTER, blob, 3)(blob);
    put("  size=");
    put_hex((DWORD)size);
    put(" high=");
    put_hex((DWORD)(size >> 32));
    put(" bytes");
    for (i = 0; i < size; i++) {
        put(" ");
        put_hex(bytes[i]);
    }
    put("\r\n");
    line("  release", SLOT(COUNT, blob, 2)(blob));
}

/* ISGN・OSGN・SDBG・PRIV の区画 (中身は 4 バイト) を持つ入れ物を `box` に作り、大きさを返す。 */
static DWORD build(void) {
    static const char *const tags[4] = {"ISGN", "OSGN", "SDBG", "PRIV"};
    unsigned char *bytes = (unsigned char *)box;
    DWORD at = 32 + 4 * 4, i, k;
    for (i = 0; i < 4; i++) {
        box[8 + i] = at;
        for (k = 0; k < 4; k++) {
            bytes[at + k] = (unsigned char)tags[i][k];
            bytes[at + 4 + k] = (unsigned char)(k == 0 ? 4 : 0);
            bytes[at + 8 + k] = (unsigned char)(0x11 * (i + 1) + k);
        }
        at += 12;
    }
    bytes[0] = 'D';
    bytes[1] = 'X';
    bytes[2] = 'B';
    bytes[3] = 'C';
    box[5] = 1;
    box[6] = at;
    box[7] = 4;
    seal(box);
    return at;
}

static void part(const char *name, DWORD code) {
    result(name, code);
    show();
}

static void query(const char *name, void *blob, const DWORD *iid) {
    DWORD code = SLOT(QUERY, blob, 0)(blob, iid, fill());
    result(name, code);
    if (code == 0) {
        line("  same", slot == (unsigned long long)blob);
        line("  release", SLOT(COUNT, blob, 2)(blob));
    }
}

void entry(void) {
    void *blob;
    unsigned char *bytes;
    DWORD size, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64d3dblob: start\r\n");

    result("create", D3DCreateBlob(8, fill()));
    blob = (void *)slot;
    bytes = SLOT(POINTER, blob, 3)(blob);
    line("  aligned", ((unsigned long long)bytes & 7u) == 0);
    for (i = 0; i < 8; i++) {
        bytes[i] = (unsigned char)(0x40 + i);
    }
    line("  addref", SLOT(COUNT, blob, 1)(blob));
    line("  release", SLOT(COUNT, blob, 2)(blob));
    query("query.unknown", blob, UNKNOWN);
    query("query.blob", blob, BLOB);
    query("query.other", blob, OTHER);
    show();
    slot = (unsigned long long)blob;
    show();

    SetLastError(1234);
    slot = 0xddddddddddddddddULL;
    result("create.null_out", D3DCreateBlob(4, NULL));
    result("create.zero", D3DCreateBlob(0, fill()));
    show();

    size = build();
    part("get.isgn", D3DGetBlobPart(box, size, 0, 0, fill()));
    part("get.sdbg", D3DGetBlobPart(box, size, 5, 0, fill()));
    part("get.both", D3DGetBlobPart(box, size, 2, 0, fill()));
    part("get.bad_part", D3DGetBlobPart(box, size, 99, 0, fill()));
    part("get.flags", D3DGetBlobPart(box, size, 0, 1, fill()));
    part("get.missing", D3DGetBlobPart(box, size, 11, 0, fill()));
    part("get.short", D3DGetBlobPart(box, 12, 0, 0, fill()));
    part("input", D3DGetInputSignatureBlob(box, size, fill()));
    part("output", D3DGetOutputSignatureBlob(box, size, fill()));
    part("input_output", D3DGetInputAndOutputSignatureBlob(box, size, fill()));
    part("debug", D3DGetDebugInfo(box, size, fill()));
    part("set.priv", D3DSetBlobPart(box, size, 10, 0, "abcd", 4, fill()));
    part("set.empty", D3DSetBlobPart(box, size, 10, 0, "abcd", 0, fill()));
    part("strip", D3DStripShader(box, size, 2, fill()));
    part("strip.none", D3DStripShader(box, size, 0, fill()));
    put("x64d3dblob: end\r\n");
    ExitProcess(42);
}
