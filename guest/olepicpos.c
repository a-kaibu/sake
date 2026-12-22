/*
 * 流れの途中の位置からの OleLoadPicture: 流れの現在の位置から読むか、終えた後の流れの位置はどこか。wicjpeg.h の最初の JPEG の前と後ろに
 * 余りのバイトを置く。
 */
#include "wic.h"
#include "wicjpeg.h"

IMPORT HRESULT WINAPI CreateStreamOnHGlobal(void *memory, DWORD delete_on_release, void **stream);
IMPORT HRESULT WINAPI OleLoadPicture(void *stream, DWORD size, DWORD run_mode, const GUID *iid, void **picture);

static const GUID IID_PICTURE = {0x7BF80980u, 0xBF32u, 0x101Au, {0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB}};

static void where(void *in) {
    DWORD at[2] = {FILLED, FILLED};
    CALL4(in, STREAM_SEEK, 0, 0, 1, at);
    line("  at", at[0]);
}

static void load(DWORD before, DWORD after, DWORD start) {
    static const unsigned char junk[64];
    void *in = FILL, *picture = FILL;
    DWORD size = files[0].size;
    line("before", before);
    line("  after", after);
    line("  start", start);
    CreateStreamOnHGlobal(NULL, 1, &in);
    CALL3(in, STREAM_WRITE, junk, before, NULL);
    CALL3(in, STREAM_WRITE, small, size, NULL);
    CALL3(in, STREAM_WRITE, junk, after, NULL);
    CALL4(in, STREAM_SEEK, start, 0, 0, NULL);
    show("  load", OleLoadPicture(in, 0, 0, &IID_PICTURE, &picture));
    line("  out", placed(picture));
    where(in);
    if (placed(picture) == 1) {
        DWORD wide = FILLED;
        CALL1(picture, 6, &wide);
        line("  wide", wide);
        RELEASE(picture);
    }
    RELEASE(in);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("size", files[0].size);
    load(0, 0, 0);
    load(0, 9, 0);
    load(5, 0, 5);
    load(5, 9, 5);
    ExitProcess(42);
}
