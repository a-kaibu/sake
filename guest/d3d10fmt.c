/*
 * Direct3D 10 の資源の限界: 段階 10.0 と 10.1 が受ける説明、写せないときに書く語、D3D11 で作った資源の D3D10 の面。
 */
#include "d3d11.h"

IMPORT DWORD WINAPI D3D10CreateDevice(void *adapter, DWORD type, void *software, DWORD flags, DWORD sdk, void **out_device);

enum { CREATE_BUFFER10 = 71, CREATE_TEXTURE_1D10, CREATE_TEXTURE_2D10, CREATE_TEXTURE_3D10 };
enum { GET_DEVICE10 = 3, GET_TYPE10 = 7, SET_PRIORITY10, GET_PRIORITY10, MAP10, UNMAP10, DESC10 };

typedef DWORD(WINAPI *CREATE10)(void *device, const DWORD *desc, const INITIAL *data, void **out);
typedef void(WINAPI *OUT1)(void *object, void *out);
typedef void(WINAPI *WORD1)(void *object, DWORD value);
typedef DWORD(WINAPI *PLAIN)(void *object);
typedef DWORD(WINAPI *MAP_BUFFER)(void *object, DWORD type, DWORD flags, void *out);
typedef DWORD(WINAPI *MAP_TEXTURE)(void *object, DWORD sub, DWORD type, DWORD flags, void *out);
typedef void(WINAPI *UNMAP_BUFFER)(void *object);
typedef void(WINAPI *UNMAP_TEXTURE)(void *object, DWORD sub);

static void *device10;

#define D3D10_IID(first) {0x9b7e4c00 + (first), 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}}
static const struct { const char *name; IID iid; } NAMES[] = {
    {"unknown", {0x00000000, 0x0000, 0x0000, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}}},
    {"child10", D3D10_IID(0)},
    {"resource10", D3D10_IID(1)},
    {"buffer10", D3D10_IID(2)},
    {"tex1d10", D3D10_IID(3)},
    {"tex2d10", D3D10_IID(4)},
    {"tex3d10", D3D10_IID(5)},
    {"child11", {0x1841e5c8, 0x16b0, 0x489b, {0xbc, 0xc8, 0x44, 0xcf, 0xb0, 0xd5, 0xde, 0xae}}},
    {"resource11", {0xdc8e63f3, 0xd12b, 0x4952, {0xb4, 0x7b, 0x5e, 0x45, 0x02, 0x6a, 0x86, 0x2d}}},
    {"buffer11", {0x48570b85, 0xd1ee, 0x4fcd, {0xa2, 0x50, 0xeb, 0x35, 0x07, 0x22, 0xb0, 0x37}}},
    {"tex2d11", {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}}},
    {"dxgiresource", {0x035f3ab4, 0x482e, 0x4e50, {0xb4, 0x1f, 0x8a, 0x7f, 0x8b, 0xd8, 0x96, 0x0b}}},
    {"dxgisurface", {0xcafcb56c, 0x6ac3, 0x4889, {0xbf, 0x47, 0x9e, 0x23, 0xbb, 0xd2, 0x60, 0xec}}},
};


IMPORT DWORD WINAPI D3D10CreateDevice1(void *adapter, DWORD type, void *software, DWORD flags, DWORD level, DWORD sdk, void **out_device);

static DWORD makes(DWORD slot, const DWORD *desc) {
    void *made = NULL;
    DWORD answer = SLOT(CREATE10, device10, slot)(device10, desc, NULL, &made);
    if (answer == 0) {
        SLOT(COUNT, made, RELEASE)(made);
    }
    return answer == 0;
}

static void formats(void) {
    DWORD f, b, k;
    static const DWORD BINDS[] = {0, 8, 0x20, 0x40};
    for (f = 0; f <= 116; f++) {
        DWORD mask = 0;
        for (b = 0; b < 4; b++) {
            DWORD plane[11] = {16, 16, 1, 1, 0, 1, 0, 0, 0, 0, 0};
            plane[4] = f;
            plane[8] = BINDS[b];
            if (BINDS[b] == 0) {
                plane[7] = 3;
                plane[9] = 0x20000;
            }
            mask |= makes(CREATE_TEXTURE_2D10, plane) << b;
        }
        put_value("", mask);
        if (f % 20 == 19) {
            done();
        }
    }
    done();
}

static void sizes(void) {
    static const DWORD WIDTHS[] = {8192, 8193, 16384, 16385, 32768, 65536, 100000, 0x1000000};
    DWORD k;
    for (k = 0; k < 8; k++) {
        DWORD wide[11] = {0, 1, 1, 1, 0x1C, 1, 0, 0, 8, 0, 0};
        DWORD tall[11] = {1, 0, 1, 1, 0x1C, 1, 0, 0, 8, 0, 0};
        DWORD chain[11] = {0, 1, 0, 1, 0x1C, 1, 0, 0, 8, 0, 0};
        wide[0] = WIDTHS[k];
        tall[1] = WIDTHS[k];
        chain[0] = WIDTHS[k];
        put_value("size", WIDTHS[k]);
        put_value("wide", makes(CREATE_TEXTURE_2D10, wide));
        put_value("tall", makes(CREATE_TEXTURE_2D10, tall));
        put_value("chain", makes(CREATE_TEXTURE_2D10, chain));
        done();
    }
}

void entry(void) {
    DWORD answer, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d10fmt: start\r\n");
    for (i = 0; i < 2; i++) {
        device10 = NULL;
        answer = i == 0 ? D3D10CreateDevice(NULL, 5, NULL, 0, 29, &device10) : D3D10CreateDevice1(NULL, 5, NULL, 0, 0xA100, 32, &device10);
        put_value("create", answer);
        done();
        formats();
        sizes();
    }
    put("d3d10fmt: end\r\n");
    ExitProcess(42);
}
