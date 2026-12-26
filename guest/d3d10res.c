/*
 * Direct3D 10 の資源: バッファと 1D・2D・3D のテクスチャを作り、説明・種類・装置・優先度・QueryInterface・マップを確かめる。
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

static void described(void *made, DWORD words) {
    DWORD desc[16];
    void *owner = NULL;
    DWORD i, type = 0xCCCCCCCC;
    fill(desc, sizeof desc, 0xCC);
    SLOT(OUT1, made, DESC10)(made, desc);
    put_words(desc, words + 1);
    SLOT(OUT1, made, GET_TYPE10)(made, &type);
    put_value("type", type);
    put_value("priority", SLOT(PLAIN, made, GET_PRIORITY10)(made));
    SLOT(WORD1, made, SET_PRIORITY10)(made, 7);
    put_value("set", SLOT(PLAIN, made, GET_PRIORITY10)(made));
    SLOT(OUT1, made, GET_DEVICE10)(made, &owner);
    put_value("device", owner == device10);
    put_value("devicecount", SLOT(COUNT, owner, RELEASE)(owner));
    put_value("count", SLOT(COUNT, made, ADD_REF)(made));
    SLOT(COUNT, made, RELEASE)(made);
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        void *got = (void *)0x11;
        DWORD answer = SLOT(QUERY, made, QUERY_INTERFACE)(made, &NAMES[i].iid, &got);
        put(" ");
        put(NAMES[i].name);
        put_value("hr", answer);
        if (answer == 0) {
            put_value("same", got == made);
            SLOT(COUNT, got, RELEASE)(got);
        }
    }
}

static void mapped(void *made, DWORD texture, DWORD subs) {
    DWORD type, sub;
    for (sub = 0; sub < subs; sub++) {
        for (type = 1; type <= 5; type++) {
            DWORD got[4], answer;
            fill(got, sizeof got, 0xCC);
            SetLastError(1234u);
            answer = texture ? SLOT(MAP_TEXTURE, made, MAP10)(made, sub, type, 0, got) : SLOT(MAP_BUFFER, made, MAP10)(made, type, 0, got);
            put_value("sub", sub);
            put_value("map", type);
            put_value("hr", answer);
            put_value("error", GetLastError());
            if (answer == 0) {
                put_value("pointer", got[0] != 0 && got[0] != 0xCCCCCCCC);
                put_words(got + 1, texture == 0 ? 0 : texture == 1 ? 0 : texture == 2 ? 2 : 3);
                if (texture) {
                    SLOT(UNMAP_TEXTURE, made, UNMAP10)(made, sub);
                } else {
                    SLOT(UNMAP_BUFFER, made, UNMAP10)(made);
                }
            } else {
                put_value("left", got[0]);
            }
        }
    }
}

static void make(const char *name, DWORD slot, const DWORD *desc, DWORD words, DWORD subs, int with_data) {
    static INITIAL data[64];
    static unsigned char zeros[0x4000];
    void *made = (void *)0x11;
    DWORD i, answer;
    for (i = 0; i < 64; i++) {
        data[i].memory = zeros;
        data[i].pitch = 64;
        data[i].slice = 256;
    }
    SetLastError(1234u);
    answer = SLOT(CREATE10, device10, slot)(device10, desc, with_data ? data : NULL, &made);
    put(name);
    put_value("hr", answer);
    put_value("error", GetLastError());
    if (answer != 0 || made == NULL) {
        put_value("out", (DWORD)made);
        done();
        return;
    }
    described(made, words);
    mapped(made, slot - CREATE_BUFFER10, subs);
    put_value("release", SLOT(COUNT, made, RELEASE)(made));
    put_value("devicecount", count(device10));
    done();
}

void entry(void) {
    /* 使い方: 既定・書き換えない・動的・ステージング。 */
    static const DWORD BUFFERS[][5] = {
        {64, 0, 1, 0, 0}, {64, 1, 2, 0, 0}, {64, 2, 1, 0x10000, 0}, {64, 2, 4, 0x10000, 0}, {64, 3, 0, 0x20000, 0}, {64, 3, 0, 0x30000, 0},
        {65, 0, 4, 0, 0}, {64, 0, 0x80, 0, 0}, {64, 0, 1, 0, 0x40}, {64, 0, 1, 0, 0x10}, {64, 0, 1, 0, 0x100}, {64, 0, 8, 0, 0}, {64, 0, 0x10, 0, 0}, {0, 0, 1, 0, 0}, {64, 0, 0x20, 0, 0},
    };
    static const DWORD LINES[][8] = {
        {8, 1, 1, 0x1C, 0, 8, 0, 0}, {8, 0, 2, 0x1C, 0, 0x28, 0, 1}, {8, 1, 1, 0x1C, 2, 8, 0x10000, 0}, {8, 1, 1, 0x1C, 3, 0, 0x30000, 0}, {8, 1, 1, 0x1C, 0, 0x80, 0, 0}, {8, 1, 1, 0x1C, 0, 8, 0, 0x100},
    };
    static const DWORD PLANES[][11] = {
        {8, 8, 1, 1, 0x1C, 1, 0, 0, 8, 0, 0}, {8, 8, 0, 2, 0x1C, 1, 0, 0, 0x28, 0, 1}, {8, 8, 1, 6, 0x1C, 1, 0, 0, 8, 0, 4}, {8, 8, 1, 1, 0x1C, 1, 0, 2, 8, 0x10000, 0}, {8, 8, 2, 1, 0x1C, 1, 0, 3, 0, 0x30000, 0},
        {8, 8, 1, 1, 0x1C, 4, 0, 0, 0x20, 0, 0}, {8, 8, 1, 1, 0x57, 1, 0, 0, 0x28, 0, 0x20}, {8, 8, 1, 1, 0x1C, 1, 0, 0, 0x28, 0, 2}, {8, 8, 1, 1, 0x1C, 1, 0, 0, 0x28, 0, 0x10}, {8, 8, 1, 1, 0x1C, 1, 0, 0, 0x28, 0, 0x200}, {8, 8, 1, 1, 0x1C, 1, 0, 0, 0x80, 0, 0},
    };
    static const DWORD VOLUMES[][9] = {
        {4, 4, 4, 1, 0x1C, 0, 8, 0, 0}, {4, 4, 4, 0, 0x1C, 0, 0x28, 0, 1}, {4, 4, 4, 1, 0x1C, 2, 8, 0x10000, 0}, {4, 4, 4, 1, 0x1C, 3, 0, 0x30000, 0}, {4, 4, 4, 1, 0x1C, 0, 0x80, 0, 0},
    };
    DWORD i, answer;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d10res: start\r\n");
    answer = D3D10CreateDevice(NULL, 5, NULL, 0, 29, &device10);
    put_value("create", answer);
    done();
    for (i = 0; i < sizeof BUFFERS / sizeof BUFFERS[0]; i++) {
        put_value("buffer", i);
        make("", CREATE_BUFFER10, BUFFERS[i], 5, 1, BUFFERS[i][1] == 1);
    }
    for (i = 0; i < sizeof LINES / sizeof LINES[0]; i++) {
        put_value("line", i);
        make("", CREATE_TEXTURE_1D10, LINES[i], 8, i == 1 ? 2 : 1, 0);
    }
    for (i = 0; i < sizeof PLANES / sizeof PLANES[0]; i++) {
        put_value("plane", i);
        make("", CREATE_TEXTURE_2D10, PLANES[i], 11, i == 4 ? 2 : 1, 0);
    }
    for (i = 0; i < sizeof VOLUMES / sizeof VOLUMES[0]; i++) {
        put_value("volume", i);
        make("", CREATE_TEXTURE_3D10, VOLUMES[i], 9, 1, 0);
    }
    put("null");
    put_value("out", SLOT(CREATE10, device10, CREATE_BUFFER10)(device10, BUFFERS[0], NULL, NULL));
    {
        void *made = (void *)0x11;
        put_value("desc", SLOT(CREATE10, device10, CREATE_BUFFER10)(device10, NULL, NULL, &made));
        put_value("made", (DWORD)made);
    }
    done();
    put("d3d10res: end\r\n");
    ExitProcess(42);
}
