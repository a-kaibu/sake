/*
 * x64 の D3DDisassemble・D3DReadFileToBlob・D3DWriteBlobToFile。出力先は 0xDD で埋め、書いた幅が分かるように上の 4 バイトが
 * 残ったかを出す。番地そのものは出さない。
 */
#include "dxbc.h"

typedef unsigned short WIDE;
IMPORT BOOL WINAPI DeleteFileA(const char *name);
IMPORT DWORD WINAPI D3DCreateBlob(unsigned long long size, void **blob);
IMPORT DWORD WINAPI D3DDisassemble(const void *data, unsigned long long size, DWORD flags, const char *comments, void **blob);
IMPORT DWORD WINAPI D3DReadFileToBlob(const WIDE *name, void **blob);
IMPORT DWORD WINAPI D3DWriteBlobToFile(void *blob, const WIDE *name, DWORD overwrite);

typedef DWORD(WINAPI *COUNT)(void *self);
typedef unsigned long long(WINAPI *SIZE)(void *self);
typedef unsigned char *(WINAPI *POINTER)(void *self);

#define SLOT(type, object, slot) ((type)(*(void ***)(object))[slot])
#define W(text) ((const WIDE *)L##text)

/* ps_5_0 の、空の署名と命令の無い本体。 */
static DWORD whole[] = {0x43425844, 0, 0, 0, 0, 1, 92, 3, 44, 60, 76, 0x4E475349, 8, 0, 8, 0x4E47534F, 8, 0, 8, 0x58454853, 8, 0x50, 2};

static unsigned long long slot;

static void **fill(void) {
    slot = 0xddddddddddddddddULL;
    SetLastError(1234);
    return (void **)&slot;
}

/* 答えと出力先の形を書き、ID3DBlob があれば大きさと中身を書いて放す。 */
static void show(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    if (slot == 0xddddddddddddddddULL) {
        put(" kept\r\n");
    } else if (slot == 0) {
        put(" null\r\n");
    } else {
        void *blob = (void *)slot;
        unsigned long long size, i;
        const unsigned char *bytes;
        put(" high_untouched=");
        put_hex((DWORD)(slot >> 32) == 0xddddddddu);
        size = SLOT(SIZE, blob, 4)(blob);
        bytes = SLOT(POINTER, blob, 3)(blob);
        put(" size=");
        put_hex((DWORD)size);
        put("\r\n ");
        for (i = 0; i < size; i++) {
            put(" ");
            put_hex(bytes[i]);
        }
        put("\r\n");
        line("  release", SLOT(COUNT, blob, 2)(blob));
    }
}

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    void *blob;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64d3dfiles: start\r\n");
    seal(whole);

    show("asm", D3DDisassemble(whole, sizeof whole, 0, NULL, fill()));
    show("asm.comments", D3DDisassemble(whole, sizeof whole, 0, "note", fill()));
    show("asm.flags", D3DDisassemble(whole, sizeof whole, 0x80000000u, NULL, fill()));
    show("asm.zero", D3DDisassemble(whole, 0, 0, NULL, fill()));
    show("asm.short", D3DDisassemble(whole, 12, 0, NULL, fill()));

    DeleteFileA("x64d3dfiles.bin");
    show("read.missing", D3DReadFileToBlob(W("x64d3dfiles.bin"), fill()));
    D3DCreateBlob(4, fill());
    blob = (void *)slot;
    *(DWORD *)SLOT(POINTER, blob, 3)(blob) = 0x64636261u;
    SetLastError(1234);
    answer("write", D3DWriteBlobToFile(blob, W("x64d3dfiles.bin"), 0));
    SetLastError(1234);
    answer("write.again", D3DWriteBlobToFile(blob, W("x64d3dfiles.bin"), 0));
    SetLastError(1234);
    answer("write.over", D3DWriteBlobToFile(blob, W("x64d3dfiles.bin"), 1));
    line("release", SLOT(COUNT, blob, 2)(blob));
    show("read", D3DReadFileToBlob(W("x64d3dfiles.bin"), fill()));
    DeleteFileA("x64d3dfiles.bin");
    put("x64d3dfiles: end\r\n");
    ExitProcess(42);
}
