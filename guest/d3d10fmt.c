/*
 * Direct3D 10 の形と寸法: 段階 10.0 と 10.1 の 2D のテクスチャが受ける形と結び先、受ける一辺の長さ。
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
    DWORD f, b;
    static const DWORD BINDS[] = {0, 8, 0x20, 0x40};
    for (f = 0; f <= 100; f++) {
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
    static const DWORD WIDTHS[] = {8192, 8193, 16384, 16385};
    DWORD k;
    for (k = 0; k < 4; k++) {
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
