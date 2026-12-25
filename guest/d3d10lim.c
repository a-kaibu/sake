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

static void try_one(const char *name, DWORD index, DWORD slot, const DWORD *desc) {
    void *made = (void *)0x11;
    DWORD answer = SLOT(CREATE10, device10, slot)(device10, desc, NULL, &made);
    put(name);
    put_value("", index);
    put_value("hr", answer);
    if (answer == 0) {
        SLOT(COUNT, made, RELEASE)(made);
    }
    done();
}

static void limits(void) {
    static const DWORD LINES[][8] = {
        {8192, 1, 1, 0x1C, 0, 8, 0, 0}, {8193, 1, 1, 0x1C, 0, 8, 0, 0}, {8, 1, 512, 0x1C, 0, 8, 0, 0}, {8, 1, 513, 0x1C, 0, 8, 0, 0}, {8, 1, 1, 0x62, 0, 8, 0, 0},
    };
    static const DWORD PLANES[][11] = {
        {8192, 1, 1, 1, 0x1C, 1, 0, 0, 8, 0, 0}, {8193, 1, 1, 1, 0x1C, 1, 0, 0, 8, 0, 0}, {1, 8193, 1, 1, 0x1C, 1, 0, 0, 8, 0, 0}, {8, 8, 1, 512, 0x1C, 1, 0, 0, 8, 0, 0}, {8, 8, 1, 513, 0x1C, 1, 0, 0, 8, 0, 0},
        {8, 8, 1, 6, 0x1C, 1, 0, 0, 8, 0, 4}, {8, 8, 1, 12, 0x1C, 1, 0, 0, 8, 0, 4}, {8, 8, 1, 7, 0x1C, 1, 0, 0, 8, 0, 4},
        {8, 8, 1, 1, 0x62, 1, 0, 0, 8, 0, 0}, {8, 8, 1, 1, 0x5F, 1, 0, 0, 8, 0, 0}, {8, 8, 1, 1, 0x57, 1, 0, 0, 0x28, 0, 0}, {8, 8, 1, 1, 0x57, 1, 0, 0, 0x28, 0, 0x20}, {8, 8, 1, 1, 0x5B, 1, 0, 0, 0x28, 0, 0x20},
        {8, 8, 1, 1, 0x57, 1, 0, 0, 0x20, 0, 0x20}, {8, 8, 1, 1, 0x55, 1, 0, 0, 8, 0, 0}, {8, 8, 1, 1, 0x56, 1, 0, 0, 8, 0, 0}, {8, 8, 1, 1, 0x73, 1, 0, 0, 8, 0, 0},
        {8, 8, 1, 1, 0x1C, 8, 0, 0, 0x20, 0, 0}, {8, 8, 1, 1, 0x1C, 16, 0, 0, 0x20, 0, 0}, {8, 8, 1, 1, 0x1C, 1, 0, 0, 0x28, 0, 3}, {16384, 1, 1, 1, 0x1C, 1, 0, 0, 8, 0, 0}, {16385, 1, 1, 1, 0x1C, 1, 0, 0, 8, 0, 0},
    };
    static const DWORD VOLUMES[][9] = {
        {2048, 1, 1, 1, 0x1C, 0, 8, 0, 0}, {2049, 1, 1, 1, 0x1C, 0, 8, 0, 0}, {1, 1, 2049, 1, 0x1C, 0, 8, 0, 0},
    };
    static const DWORD BUFFERS[][5] = {
        {64, 0, 1, 0, 2}, {64, 0, 1, 0, 1}, {64, 0, 8, 0, 4}, {4096 * 16 + 16, 0, 4, 0, 0}, {64, 0, 5, 0, 0}, {64, 0, 0, 0, 0}, {64, 2, 8, 0x10000, 0},
    };
    DWORD i;
    for (i = 0; i < sizeof LINES / sizeof LINES[0]; i++) {
        try_one("line", i, CREATE_TEXTURE_1D10, LINES[i]);
    }
    for (i = 0; i < sizeof PLANES / sizeof PLANES[0]; i++) {
        try_one("plane", i, CREATE_TEXTURE_2D10, PLANES[i]);
    }
    for (i = 0; i < sizeof VOLUMES / sizeof VOLUMES[0]; i++) {
        try_one("volume", i, CREATE_TEXTURE_3D10, VOLUMES[i]);
    }
    for (i = 0; i < sizeof BUFFERS / sizeof BUFFERS[0]; i++) {
        try_one("buffer", i, CREATE_BUFFER10, BUFFERS[i]);
    }
}

static void failures(void) {
    static const DWORD PLANE[11] = {8, 8, 1, 1, 0x1C, 1, 0, 0, 8, 0, 0};
    static const DWORD VOLUME[9] = {4, 4, 4, 1, 0x1C, 0, 8, 0, 0};
    static const DWORD STAGING[11] = {8, 8, 1, 1, 0x1C, 1, 0, 3, 0, 0x20000, 0};
    static const struct { const DWORD *desc; DWORD slot; } CASES[] = {{PLANE, CREATE_TEXTURE_2D10}, {VOLUME, CREATE_TEXTURE_3D10}, {STAGING, CREATE_TEXTURE_2D10}};
    DWORD i;
    for (i = 0; i < 3; i++) {
        void *made = NULL;
        DWORD got[4], answer;
        SLOT(CREATE10, device10, CASES[i].slot)(device10, CASES[i].desc, NULL, &made);
        fill(got, sizeof got, 0xCC);
        answer = SLOT(MAP_TEXTURE, made, MAP10)(made, 0, 2, 0, got);
        put_value("fail", i);
        put_value("hr", answer);
        put_words(got, 4);
        fill(got, sizeof got, 0xCC);
        answer = SLOT(MAP_TEXTURE, made, MAP10)(made, 9, 1, 0, got);
        put_value("sub", answer);
        put_words(got, 4);
        fill(got, sizeof got, 0xCC);
        answer = SLOT(MAP_TEXTURE, made, MAP10)(made, 0, 0, 0, got);
        put_value("zero", answer);
        put_words(got, 4);
        SLOT(COUNT, made, RELEASE)(made);
        done();
    }
}

typedef DWORD(WINAPI *CREATE11)(void *device, const DWORD *desc, const INITIAL *data, void **out);

static void from11(void) {
    static const DWORD BUFFERS[][6] = {
        {64, 0, 1, 0, 0, 0}, {64, 0, 0x88, 0, 0x40, 4}, {64, 0, 0x80, 0, 0x20, 0}, {64, 0, 8, 0, 0x10, 0},
    };
    static const DWORD PLANES[][11] = {
        {8, 8, 1, 1, 0x1C, 1, 0, 0, 0x28, 0, 0}, {8, 8, 1, 1, 0x57, 1, 0, 0, 0x28, 0, 0x200}, {8, 8, 1, 1, 0x1C, 1, 0, 0, 0x28, 0, 0x100}, {8, 8, 1, 1, 0x1C, 1, 0, 0, 0xA8, 0, 0}, {8, 8, 1, 1, 0x62, 1, 0, 0, 8, 0, 0}, {16384, 1, 1, 1, 0x1C, 1, 0, 0, 8, 0, 0},
    };
    open_device();
    DWORD i;
    for (i = 0; i < sizeof BUFFERS / sizeof BUFFERS[0] + sizeof PLANES / sizeof PLANES[0]; i++) {
        DWORD buffers = sizeof BUFFERS / sizeof BUFFERS[0];
        void *made = NULL, *face = (void *)0x11, *owner = (void *)0x11;
        DWORD desc[16], answer;
        answer = SLOT(CREATE11, device, i < buffers ? 3 : 5)(device, i < buffers ? BUFFERS[i] : PLANES[i - buffers], NULL, &made);
        put_value("from", i);
        put_value("make", answer);
        if (answer == 0) {
            answer = SLOT(QUERY, made, QUERY_INTERFACE)(made, i < buffers ? &NAMES[3].iid : &NAMES[5].iid, &face);
            put_value("hr", answer);
            if (answer == 0) {
                fill(desc, sizeof desc, 0xCC);
                SLOT(OUT1, face, DESC10)(face, desc);
                put_words(desc, i < buffers ? 6 : 12);
                SLOT(OUT1, face, GET_DEVICE10)(face, &owner);
                put_value("device", (DWORD)owner != 0);
                if (owner != NULL) {
                    SLOT(COUNT, owner, RELEASE)(owner);
                }
                SLOT(COUNT, face, RELEASE)(face);
            }
            SLOT(COUNT, made, RELEASE)(made);
        }
        done();
    }
}

static void from10(void) {
    static const DWORD PLANE[11] = {8, 8, 1, 1, 0x1C, 1, 0, 0, 0x28, 0, 0};
    static const DWORD SHARED[11] = {8, 8, 1, 1, 0x1C, 1, 0, 0, 0x28, 0, 2};
    static const DWORD BUFFER[5] = {64, 0, 1, 0, 0};
    static const struct { const DWORD *desc; DWORD slot, iid; } CASES[] = {{PLANE, CREATE_TEXTURE_2D10, 9}, {SHARED, CREATE_TEXTURE_2D10, 9}, {BUFFER, CREATE_BUFFER10, 8}};
    DWORD i;
    for (i = 0; i < 3; i++) {
        void *made = NULL, *face = NULL;
        DWORD desc[16];
        SLOT(CREATE10, device10, CASES[i].slot)(device10, CASES[i].desc, NULL, &made);
        SLOT(QUERY, made, QUERY_INTERFACE)(made, i == 2 ? &NAMES[9].iid : &NAMES[10].iid, &face);
        fill(desc, sizeof desc, 0xCC);
        SLOT(OUT1, face, 10)(face, desc);
        put_value("to11", i);
        done();
        put_words(desc, i == 2 ? 7 : 12);
        SLOT(COUNT, face, RELEASE)(face);
        SLOT(COUNT, made, RELEASE)(made);
        done();
    }
}

void entry(void) {
    DWORD answer, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d10lim: start\r\n");
    for (i = 0; i < 3; i++) {
        device10 = NULL;
        answer = i == 0 ? D3D10CreateDevice(NULL, 5, NULL, 0, 29, &device10) : i == 1 ? D3D10CreateDevice1(NULL, 5, NULL, 0, 0xA100, 32, &device10) : D3D10CreateDevice(NULL, 5, NULL, 0x20, 29, &device10);
        put_value("create", answer);
        done();
        limits();
        failures();
        from10();
    }
    from11();
    put("d3d10lim: end\r\n");
    ExitProcess(42);
}
