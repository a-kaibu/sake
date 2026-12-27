/*
 * x64 から呼ぶ ole32 の GUID の文字と割り当ての関数 (CoInitializeEx・StringFromCLSID・StringFromIID・IIDFromString・
 * IsEqualGUID・CoTaskMemAlloc・CoTaskMemRealloc・CoTaskMemFree)。番地は機械ごとに違うので、比べた結果と文字だけを書く。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD data1;
    unsigned short data2, data3;
    unsigned char data4[8];
} GUID;

IMPORT LONG WINAPI CoInitializeEx(void *reserved, DWORD flags);
IMPORT void WINAPI CoUninitialize(void);
IMPORT LONG WINAPI StringFromCLSID(const GUID *id, WCHAR **text);
IMPORT LONG WINAPI StringFromIID(const GUID *id, WCHAR **text);
IMPORT LONG WINAPI IIDFromString(const WCHAR *text, GUID *id);
IMPORT BOOL WINAPI IsEqualGUID(const GUID *left, const GUID *right);
IMPORT void *WINAPI CoTaskMemAlloc(unsigned long long size);
IMPORT void *WINAPI CoTaskMemRealloc(void *block, unsigned long long size);
IMPORT void WINAPI CoTaskMemFree(void *block);

static void wide(const char *name, const WCHAR *text) {
    char narrow[64];
    DWORD i;
    for (i = 0; i < 63 && text[i] != 0; i++) {
        narrow[i] = (char)text[i];
    }
    narrow[i] = 0;
    put(name);
    put("=");
    put(narrow);
    put("\r\n");
}

static void texts(void) {
    static const GUID id = {0x00021401u, 0x0000, 0x0000, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
    GUID back = {0, 0, 0, {0}};
    WCHAR *text = NULL;
    line("string.clsid", (DWORD)StringFromCLSID(&id, &text));
    wide("clsid", text);
    line("parse", (DWORD)IIDFromString(text, &back));
    line("parse.same", (DWORD)IsEqualGUID(&id, &back));
    back.data1 = 0;
    line("changed.same", (DWORD)IsEqualGUID(&id, &back));
    CoTaskMemFree(text);
    line("string.iid", (DWORD)StringFromIID(&id, &text));
    wide("iid", text);
    CoTaskMemFree(text);
}

static void blocks(void) {
    unsigned char *block = CoTaskMemAlloc(16);
    line("alloc", (DWORD)(block != NULL));
    block[15] = 0x5a;
    block = CoTaskMemRealloc(block, 4096);
    line("grow", (DWORD)(block != NULL && block[15] == 0x5a));
    line("release", (DWORD)(CoTaskMemRealloc(block, 0) == NULL));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64oletext: start\r\n");
    line("init", (DWORD)CoInitializeEx(NULL, 2));
    line("again", (DWORD)CoInitializeEx(NULL, 2));
    CoUninitialize();
    CoUninitialize();
    texts();
    blocks();
    put("x64oletext: end\r\n");
    ExitProcess(42);
}
