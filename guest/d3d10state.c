/*
 * Direct3D 10 の状態: 混ぜ方・深さとステンシル・塗り方・標本の取り方の状態を D3D10 の装置で作り、説明と QueryInterface を確かめる。
 */
#include "d3d11.h"

IMPORT DWORD WINAPI D3D10CreateDevice1(void *adapter, DWORD type, void *software, DWORD flags, DWORD level, DWORD sdk, void **out_device);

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
    {"child11", {0x1841e5c8, 0x16b0, 0x489b, {0xbc, 0xc8, 0x44, 0xcf, 0xb0, 0xd5, 0xde, 0xae}}},
    {"blend10", {0xedad8d19, 0x8a35, 0x4d6d, {0x85, 0x66, 0x2e, 0xa2, 0x76, 0xcd, 0xe1, 0x61}}},
    {"blend101", {0xedad8d99, 0x8a35, 0x4d6d, {0x85, 0x66, 0x2e, 0xa2, 0x76, 0xcd, 0xe1, 0x61}}},
    {"depth10", {0x2b4b1cc8, 0xa4ad, 0x41f8, {0x83, 0x22, 0xca, 0x86, 0xfc, 0x3e, 0xc6, 0x75}}},
    {"raster10", {0xa2a07292, 0x89af, 0x4345, {0xbe, 0x2e, 0xc5, 0x3d, 0x9f, 0xbb, 0x6e, 0x9f}}},
    {"sampler10", D3D10_IID(0x0C)},
    {"blend11", {0x75b68faa, 0x347d, 0x4159, {0x8f, 0x45, 0xa0, 0x64, 0x0f, 0x01, 0xcd, 0x9a}}},
    {"blend111", {0xcc86fabe, 0xda55, 0x401d, {0x85, 0xe7, 0xe3, 0xc9, 0xde, 0x28, 0x77, 0xe9}}},
    {"depth11", {0x03823efb, 0x8d8f, 0x4e1c, {0x9a, 0xa2, 0xf6, 0x4b, 0xb2, 0xcb, 0xfd, 0xf1}}},
    {"raster11", {0x9bb4ab81, 0xab1a, 0x4d8f, {0xb5, 0x06, 0xfc, 0x04, 0x20, 0x0b, 0x6e, 0xe7}}},
    {"sampler11", {0xda6fea51, 0x564c, 0x4487, {0x98, 0x10, 0xf0, 0xd0, 0xf9, 0xb4, 0xe3, 0xa5}}},
};

enum { CREATE_BLEND10 = 83, CREATE_DEPTH10, CREATE_RASTER10, CREATE_SAMPLER10, CREATE_BLEND101 = 99 };
enum { STATE_DESC10 = 7, STATE_DESC101 = 8 };
typedef DWORD(WINAPI *STATE10)(void *device, const DWORD *desc, void **out);

static void queried(void *made) {
    DWORD i;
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

static DWORD words_of(DWORD slot) {
    return slot == CREATE_BLEND10 ? 17 : slot == CREATE_BLEND101 ? 66 : slot == CREATE_RASTER10 ? 10 : 13;
}

static void state(const char *name, DWORD slot, const DWORD *desc, int names) {
    void *made = (void *)0x11, *again = (void *)0x11, *owner = NULL;
    DWORD words[70], answer;
    SetLastError(1234u);
    answer = SLOT(STATE10, device10, slot)(device10, desc, &made);
    put(name);
    put_value("hr", answer);
    put_value("error", GetLastError());
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return;
    }
    fill(words, sizeof words, 0xCC);
    SLOT(OUT1, made, STATE_DESC10)(made, words);
    if (slot == CREATE_DEPTH10) {
        words[4] &= 0xFFFF;
    }
    put_words(words, slot == CREATE_BLEND101 ? 17 : words_of(slot) + 1);
    if (slot == CREATE_BLEND101) {
        fill(words, sizeof words, 0xCC);
        SLOT(OUT1, made, STATE_DESC101)(made, words);
        put_words(words, 67);
    }
    if (slot == CREATE_BLEND10 || slot == CREATE_BLEND101) {
        void *other = NULL;
        if (slot == CREATE_BLEND10) {
            fill(words, sizeof words, 0xCC);
            SLOT(OUT1, made, STATE_DESC101)(made, words);
            put_words(words, 67);
        }
        if (SLOT(QUERY, made, QUERY_INTERFACE)(made, &NAMES[8].iid, &other) == 0) {
            fill(words, sizeof words, 0xCC);
            SLOT(OUT1, other, STATE_DESC10)(other, words);
            {
                DWORD t;
                for (t = 0; t < 8; t++) {
                    words[2 + 8 * t + 7] &= 0xFF;
                }
            }
            put_words(words, 67);
            SLOT(COUNT, other, RELEASE)(other);
        }
    }
    SLOT(STATE10, device10, slot)(device10, desc, &again);
    put_value("shared", again == made);
    put_value("count", SLOT(COUNT, again, RELEASE)(again));
    SLOT(OUT1, made, GET_DEVICE10)(made, &owner);
    put_value("device", owner == device10);
    put_value("devicecount", SLOT(COUNT, owner, RELEASE)(owner));
    if (names) {
        queried(made);
    }
    put_value("release", SLOT(COUNT, made, RELEASE)(made));
    done();
}

static const DWORD BLEND10[][17] = {
    {0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 2, 1, 1, 0x0F0F0F0F, 0x0F0F0F0F},
    {1, 1, 0, 1, 0, 0, 0, 0, 0, 5, 6, 1, 2, 1, 1, 0x030F030F, 0},
    {0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 2, 3, 4, 5, 0x0F0F0F0F, 0x0F0F0F0F},
    {0, 1, 1, 1, 1, 1, 1, 1, 1, 20, 1, 1, 2, 1, 1, 0x0F0F0F0F, 0x0F0F0F0F},
    {0, 1, 0, 0, 0, 0, 0, 0, 0, 3, 1, 1, 2, 1, 1, 0x0F0F0F0F, 0x0F0F0F0F},
    {0, 1, 0, 0, 0, 0, 0, 0, 0, 16, 1, 1, 2, 1, 1, 0x0F0F0F0F, 0x0F0F0F0F},
    {0, 1, 1, 1, 1, 1, 1, 1, 1, 5, 6, 1, 2, 1, 1, 0x0F0F0F0F, 0x0F0F0F0F},
    {0, 0, 0, 0, 0, 0, 0, 0, 0, 20, 20, 9, 20, 20, 9, 0x0F0F0F0F, 0x0F0F0F0F},
    {0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 3, 1, 1, 0x0F0F0F0F, 0x0F0F0F0F},
    {0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 2, 1, 1, 0x0F0F0F1F, 0x0F0F0F0F},
    {2, 2, 0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 2, 1, 1, 0x0F0F0F0F, 0x0F0F0F0F},
};
static const DWORD DEPTHS[][13] = {
    {1, 1, 2, 0, 0xFFFF, 1, 1, 1, 8, 1, 1, 1, 8},
    {0, 0, 4, 1, 0x1234, 2, 3, 4, 5, 6, 7, 8, 1},
    {1, 1, 9, 0, 0xFFFF, 1, 1, 1, 8, 1, 1, 1, 8},
};
static const DWORD RASTERS[][10] = {
    {3, 3, 0, 0, 0, 0, 1, 0, 0, 0},
    {2, 1, 1, 5, 0x3F800000, 0x40000000, 0, 1, 1, 1},
    {1, 3, 0, 0, 0, 0, 1, 0, 0, 0},
};
static const DWORD SAMPLERS[][13] = {
    {0x15, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF},
    {0x55, 3, 3, 3, 0, 16, 4, 0x3F000000, 0, 0, 0, 0, 0},
    {0, 4, 4, 4, 0x3F800000, 0, 0, 0x3F800000, 0x3F800000, 0x3F800000, 0x3F800000, 0, 0x40000000},
    {0x200, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0},
    {0x100, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0},
    {0x180, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0},
    {0x95, 1, 1, 1, 0, 1, 3, 0, 0, 0, 0, 0, 0},
};

static void from10(void) {
    DWORD blend101[66];
    DWORD i, k;
    for (i = 0; i < sizeof BLEND10 / sizeof BLEND10[0]; i++) {
        state("blend", CREATE_BLEND10, BLEND10[i], i == 0);
    }
    for (k = 0; k < 4; k++) {
        fill(blend101, sizeof blend101, 0);
        blend101[0] = k == 1;
        blend101[1] = k >= 2;
        for (i = 0; i < 8; i++) {
            DWORD *target = blend101 + 2 + 8 * i;
            target[0] = k == 3 ? i == 1 : 0;
            target[1] = k == 3 ? 2 + i : 2;
            target[2] = 1;
            target[3] = 1;
            target[4] = 2;
            target[5] = 1;
            target[6] = 1;
            target[7] = k == 2 ? i : 0x0F;
        }
        state("blend101", CREATE_BLEND101, blend101, k == 0);
    }
    for (i = 0; i < sizeof DEPTHS / sizeof DEPTHS[0]; i++) {
        state("depth", CREATE_DEPTH10, DEPTHS[i], i == 0);
    }
    for (i = 0; i < sizeof RASTERS / sizeof RASTERS[0]; i++) {
        state("raster", CREATE_RASTER10, RASTERS[i], i == 0);
    }
    for (i = 0; i < sizeof SAMPLERS / sizeof SAMPLERS[0]; i++) {
        state("sampler", CREATE_SAMPLER10, SAMPLERS[i], i == 0);
    }
    state("nodesc", CREATE_BLEND10, NULL, 0);
    state("nodesc101", CREATE_BLEND101, NULL, 0);
    state("nodescdepth", CREATE_DEPTH10, NULL, 0);
    state("nodescraster", CREATE_RASTER10, NULL, 0);
    state("nodescsampler", CREATE_SAMPLER10, NULL, 0);
    fill(blend101, sizeof blend101, 0);
    state("zero101", CREATE_BLEND101, blend101, 0);
    put_value("nullout", SLOT(STATE10, device10, CREATE_DEPTH10)(device10, DEPTHS[0], NULL));
    done();
}

typedef DWORD(WINAPI *CREATE11)(void *device, const void *desc, void **out);
typedef void(WINAPI *TAKE10)(void *object, void **out);

static const IID DEVICE1 = {0xa04bfb29, 0x08ef, 0x43d6, {0xa4, 0x9c, 0xa9, 0xbd, 0xbd, 0xcb, 0xe6, 0x86}};

static void faced(const char *name, void *made) {
    void *face = NULL;
    DWORD words[70], answer;
    answer = SLOT(QUERY, made, QUERY_INTERFACE)(made, &NAMES[3].iid, &face);
    put(name);
    put_value("hr", answer);
    if (answer == 0) {
        fill(words, sizeof words, 0xCC);
        SLOT(OUT1, face, STATE_DESC10)(face, words);
        put_words(words, 18);
        fill(words, sizeof words, 0xCC);
        SLOT(OUT1, face, STATE_DESC101)(face, words);
        put_words(words, 67);
        SLOT(COUNT, face, RELEASE)(face);
    }
    done();
}

static void second_target(void) {
    static const DWORD SECOND[66] = {0, 1, 0, 2, 1, 1, 2, 1, 1, 15, 1, 5, 6, 1, 2, 1, 1, 7};
    static const DWORD THIRD[66] = {0, 1, 0, 2, 1, 1, 2, 1, 1, 15, 1, 5, 6, 1, 2, 1, 1, 7, 1, 3, 4, 2, 5, 6, 3, 1};
    DWORD logic[82];
    void *made = NULL, *device1 = NULL;
    DWORD i, answer;
    if (SLOT(CREATE11, device, 20)(device, SECOND, &made) == 0) {
        faced("second", made);
        SLOT(COUNT, made, RELEASE)(made);
    }
    if (SLOT(CREATE11, device, 20)(device, THIRD, &made) == 0) {
        faced("third", made);
        SLOT(COUNT, made, RELEASE)(made);
    }
    fill(logic, sizeof logic, 0);
    for (i = 0; i < 8; i++) {
        DWORD *target = logic + 2 + 10 * i;
        target[1] = 1;
        target[2] = 2;
        target[3] = 1;
        target[4] = 1;
        target[5] = 2;
        target[6] = 1;
        target[7] = 1;
        target[8] = 6;
        target[9] = 15;
    }
    answer = SLOT(QUERY, device, QUERY_INTERFACE)(device, &DEVICE1, &device1);
    put("device1");
    put_value("hr", answer);
    done();
    if (answer == 0) {
        made = NULL;
        answer = SLOT(CREATE11, device1, 45)(device1, logic, &made);
        put("logic");
        put_value("make", answer);
        done();
        if (answer == 0) {
            faced("logic", made);
            SLOT(COUNT, made, RELEASE)(made);
        }
        SLOT(COUNT, device1, RELEASE)(device1);
    }
}

static void from11(void) {
    /* D3D11 の装置の状態の D3D10 の面。slot は ID3D11Device の番号。 */
    static const DWORD BLEND11[66] = {0, 1, 1, 2, 1, 1, 2, 1, 1, 15, 1, 5, 6, 1, 2, 1, 1, 15};
    static const DWORD DEPTH11[13] = {1, 1, 2, 0, 0xFFFF, 1, 1, 1, 8, 1, 1, 1, 8};
    static const DWORD RASTER11[10] = {3, 3, 0, 0, 0, 0, 1, 0, 0, 0};
    static const DWORD SAMPLER11[13] = {0x15, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    static const struct { const char *name; DWORD slot, iid10, words; const DWORD *desc; } CASES[] = {
        {"blend11", 20, 3, 18, BLEND11}, {"blend111", 20, 4, 67, BLEND11}, {"depth11", 21, 5, 14, DEPTH11}, {"raster11", 22, 6, 11, RASTER11}, {"sampler11", 23, 7, 14, SAMPLER11},
    };
    DWORD i;
    open_device();
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        void *made = NULL, *face = (void *)0x11, *owner = (void *)0x11;
        DWORD words[70], answer;
        answer = SLOT(CREATE11, device, CASES[i].slot)(device, CASES[i].desc, &made);
        put(CASES[i].name);
        put_value("make", answer);
        if (answer == 0) {
            answer = SLOT(QUERY, made, QUERY_INTERFACE)(made, &NAMES[CASES[i].iid10].iid, &face);
            put_value("hr", answer);
            if (answer == 0) {
                fill(words, sizeof words, 0xCC);
                SLOT(OUT1, face, CASES[i].iid10 == 4 ? STATE_DESC101 : STATE_DESC10)(face, words);
                if (CASES[i].iid10 == 5) {
                    words[4] &= 0xFFFF;
                }
                put_words(words, CASES[i].words);
                SLOT(OUT1, face, GET_DEVICE10)(face, &owner);
                put_value("owner", (DWORD)owner);
                queried(face);
                SLOT(COUNT, face, RELEASE)(face);
            }
            SLOT(COUNT, made, RELEASE)(made);
        }
        done();
    }
}

/* 機能の段 10.0 の装置での標本の取り方と、描く先ごとに分ける混ぜ方。 */
static void level10(void) {
    DWORD blend101[66];
    DWORD i, answer;
    SLOT(COUNT, device10, RELEASE)(device10);
    answer = D3D10CreateDevice1(NULL, 5, NULL, 0, 0xA000, 32, &device10);
    put_value("create100", answer);
    done();
    for (i = 0; i < sizeof SAMPLERS / sizeof SAMPLERS[0]; i++) {
        state("sampler100", CREATE_SAMPLER10, SAMPLERS[i], 0);
    }
    fill(blend101, sizeof blend101, 0);
    blend101[1] = 1;
    for (i = 0; i < 8; i++) {
        DWORD *target = blend101 + 2 + 8 * i;
        target[0] = i == 1;
        target[1] = i == 1 ? 5 : 2;
        target[2] = 1;
        target[3] = 1;
        target[4] = 2;
        target[5] = 1;
        target[6] = 1;
        target[7] = 15;
    }
    state("blend100", CREATE_BLEND101, blend101, 0);
}

void entry(void) {
    DWORD answer;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d10state: start\r\n");
    answer = D3D10CreateDevice1(NULL, 5, NULL, 0, 0xA100, 32, &device10);
    put_value("create", answer);
    done();
    from10();
    from11();
    second_target();
    level10();
    put("d3d10state: end\r\n");
    ExitProcess(42);
}
