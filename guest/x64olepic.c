/*
 * x64 の OleLoadPicture と IPicture の方法。BMP を流れから読み、出力先の書いた幅、get_* の答え、Render の画素、Release の残りを出す。
 */
#include "out.h"

typedef long LONG32;
IMPORT void *WINAPI GlobalAlloc(DWORD flags, unsigned long long size);
IMPORT void *WINAPI GlobalLock(void *memory);
IMPORT BOOL WINAPI GlobalUnlock(void *memory);
IMPORT DWORD WINAPI CreateStreamOnHGlobal(void *memory, BOOL release, void **stream);
IMPORT DWORD WINAPI OleLoadPicture(void *stream, LONG32 size, BOOL run, const void *iid, void **picture);
IMPORT void *WINAPI CreateCompatibleDC(void *dc);
IMPORT void *WINAPI CreateDIBSection(void *dc, const void *info, DWORD usage, void **bits, void *section, DWORD offset);
IMPORT void *WINAPI SelectObject(void *dc, void *object);
IMPORT BOOL WINAPI DeleteDC(void *dc);

static const unsigned char IID_PICTURE[16] = {0x80, 0x09, 0xF8, 0x7B, 0x32, 0xBF, 0x1A, 0x10, 0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB};

#define VT(object) (*(void ***)(object))
typedef DWORD(WINAPI *COUNT)(void *);
typedef DWORD(WINAPI *GET)(void *, void *);
typedef DWORD(WINAPI *RENDER)(void *, void *, LONG32, LONG32, LONG32, LONG32, LONG32, LONG32, LONG32, LONG32, const void *);

static unsigned char file[54 + 16 * 3];

static void put32(unsigned char *at, DWORD value) {
    at[0] = (unsigned char)value;
    at[1] = (unsigned char)(value >> 8);
    at[2] = (unsigned char)(value >> 16);
    at[3] = (unsigned char)(value >> 24);
}

/* ハンドルの値は実行ごとに違うので、`hidden` では 0 でないかだけを出す。 */
static void get(const char *name, void *picture, int slot, BOOL hidden) {
    DWORD got[2] = {0xddddddddu, 0xddddddddu};
    DWORD result, error;
    SetLastError(1234);
    result = ((GET)VT(picture)[slot])(picture, got);
    error = GetLastError();
    put(name);
    put("=");
    put_hex(result);
    put(" ");
    put_hex(hidden ? got[0] != 0 : got[0]);
    put(" ");
    put_hex(got[1]);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    struct {
        DWORD size;
        LONG32 width, height;
        unsigned short planes, bits;
        DWORD compression, image;
        LONG32 x, y;
        DWORD used, important;
    } info = {40, 5, -3, 1, 32, 0, 0, 0, 0, 0, 0};
    unsigned long long slot = 0xddddddddddddddddull, stream_slot = 0;
    unsigned char *to;
    void *memory, *picture, *stream, *dc, *bitmap, *bits = NULL;
    DWORD i, result, error;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64olepic: start\r\n");

    for (i = 54; i < sizeof file; i++) {
        file[i] = (unsigned char)(i * 37 + (i >> 3));
    }
    file[0] = 'B';
    file[1] = 'M';
    put32(file + 2, sizeof file);
    put32(file + 10, 54);
    put32(file + 14, 40);
    put32(file + 18, 5);
    put32(file + 22, 3);
    file[26] = 1;
    file[28] = 24;

    memory = GlobalAlloc(2, sizeof file);
    to = GlobalLock(memory);
    for (i = 0; i < sizeof file; i++) {
        to[i] = file[i];
    }
    GlobalUnlock(memory);
    CreateStreamOnHGlobal(memory, TRUE, (void **)&stream_slot);
    stream = (void *)stream_slot;

    SetLastError(1234);
    result = OleLoadPicture(stream, 0, FALSE, IID_PICTURE, (void **)&slot);
    error = GetLastError();
    line("load", result);
    line("  error", error);
    line("  high_untouched", (DWORD)(slot >> 32) == 0xddddddddu);
    picture = (void *)slot;

    get("handle", picture, 3, TRUE);
    get("type", picture, 5, FALSE);
    get("width", picture, 6, FALSE);
    get("height", picture, 7, FALSE);

    dc = CreateCompatibleDC(NULL);
    bitmap = CreateDIBSection(dc, &info, 0, &bits, NULL, 0);
    SelectObject(dc, bitmap);
    SetLastError(1234);
    result = ((RENDER)VT(picture)[8])(picture, dc, 0, 0, 5, 3, 0, 79, 132, -79, NULL);
    error = GetLastError();
    line("render", result);
    line("  error", error);
    for (i = 0; i < 15; i++) {
        put(" ");
        put_hex(((DWORD *)bits)[i] & 0xFFFFFFu);
    }
    put("\r\n");
    DeleteDC(dc);
    line("release", ((COUNT)VT(picture)[2])(picture));
    put("x64olepic: end\r\n");
    ExitProcess(42);
}
