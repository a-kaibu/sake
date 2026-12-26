/*
 * Direct3D 10 の見え方: ShaderResourceView・RenderTargetView・DepthStencilView を D3D10 の装置で作り、説明・資源・装置・QueryInterface を確かめる。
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
    {"view10", {0xc902b03f, 0x60a7, 0x49ba, {0x99, 0x36, 0x2a, 0x3a, 0xb3, 0x7a, 0x7e, 0x33}}},
    {"srv10", D3D10_IID(7)},
    {"rtv10", D3D10_IID(8)},
    {"dsv10", D3D10_IID(9)},
    {"srv101", D3D10_IID(0x87)},
    {"child11", {0x1841e5c8, 0x16b0, 0x489b, {0xbc, 0xc8, 0x44, 0xcf, 0xb0, 0xd5, 0xde, 0xae}}},
    {"view11", {0x839d1216, 0xbb2e, 0x412b, {0xb7, 0xf4, 0xa9, 0xdb, 0xeb, 0xe0, 0x8e, 0xd1}}},
    {"srv11", {0xb0e06fe0, 0x8192, 0x4e1a, {0xb1, 0xca, 0x36, 0xd7, 0x41, 0x47, 0x10, 0xb2}}},
    {"rtv11", {0xdfdba067, 0x0b8d, 0x4865, {0x87, 0x5b, 0xd7, 0xb4, 0x51, 0x6c, 0xc1, 0x64}}},
    {"dsv11", {0x9fdac92a, 0x1876, 0x48c3, {0xaf, 0xad, 0x25, 0xb9, 0x4f, 0x84, 0xa9, 0xb6}}},
    {"dxgisurface", {0xcafcb56c, 0x6ac3, 0x4889, {0xbf, 0x47, 0x9e, 0x23, 0xbb, 0xd2, 0x60, 0xec}}},
};

enum { CREATE_SRV10 = 75, CREATE_RTV10, CREATE_DSV10, CREATE_SRV101 = 98 };
enum { GET_RESOURCE10 = 7, VIEW_DESC10 = 8, VIEW_DESC101 = 9 };
typedef DWORD(WINAPI *VIEW10)(void *device, void *resource, const DWORD *desc, void **out);
typedef void(WINAPI *TAKE10)(void *object, void **out);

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

/* GetDesc が書く共用体の、使わない語は実機では未初期化なので、次元ごとに意味のある語だけを出す。kind は 0 が SRV、1 が RTV、2 が DSV。 */
static DWORD used(DWORD kind, DWORD dimension) {
    static const DWORD WORDS[3][12] = {
        {0, 4, 4, 6, 4, 6, 2, 4, 4, 4, 6, 0},
        {0, 4, 3, 5, 3, 5, 2, 4, 5, 0, 0, 0},
        {0, 3, 5, 3, 5, 2, 4, 0, 0, 0, 0, 0},
    };
    return dimension < 12 && WORDS[kind][dimension] != 0 ? WORDS[kind][dimension] : 2;
}

static DWORD view_kind(DWORD slot) {
    return slot == CREATE_RTV10 ? 1 : slot == CREATE_DSV10 ? 2 : 0;
}

static void viewed(DWORD slot, void *resource, const DWORD *desc, int names) {
    void *made = (void *)0x11, *owner = NULL, *back = NULL;
    DWORD words[10], answer;
    SetLastError(1234u);
    answer = SLOT(VIEW10, device10, slot)(device10, resource, desc, &made);
    put_value("hr", answer);
    put_value("error", GetLastError());
    if (answer != 0) {
        put_value("out", (DWORD)made);
        return;
    }
    fill(words, sizeof words, 0xCC);
    SLOT(OUT1, made, VIEW_DESC10)(made, words);
    put_words(words, used(view_kind(slot), words[1]));
    if (slot == CREATE_SRV101) {
        fill(words, sizeof words, 0xCC);
        SLOT(OUT1, made, VIEW_DESC101)(made, words);
        put_words(words, used(0, words[1]));
    }
    SLOT(TAKE10, made, GET_RESOURCE10)(made, &back);
    put_value("resource", back == resource);
    put_value("resourcecount", SLOT(COUNT, back, RELEASE)(back));
    SLOT(OUT1, made, GET_DEVICE10)(made, &owner);
    put_value("device", owner == device10);
    put_value("devicecount", SLOT(COUNT, owner, RELEASE)(owner));
    put_value("count", SLOT(COUNT, made, ADD_REF)(made));
    SLOT(COUNT, made, RELEASE)(made);
    if (names) {
        queried(made);
    }
    put_value("release", SLOT(COUNT, made, RELEASE)(made));
}

static void *texture(DWORD slot, const DWORD *desc) {
    void *made = NULL;
    DWORD answer = SLOT(CREATE10, device10, slot)(device10, desc, NULL, &made);
    put_value("resource", answer);
    return made;
}

static void each(const char *name, void *resource, DWORD slot, const DWORD (*descs)[6], DWORD count, int names) {
    DWORD i;
    put(name);
    put(" null");
    viewed(slot, resource, NULL, names);
    done();
    for (i = 0; i < count; i++) {
        put(name);
        put_value("", i);
        viewed(slot, resource, descs[i], 0);
        done();
    }
}

static void views(void) {
    static const DWORD PLANE[11] = {8, 8, 0, 2, 0x1B, 1, 0, 0, 0x28, 0, 0};
    static const DWORD DEPTH[11] = {8, 8, 1, 1, 0x2D, 1, 0, 0, 0x40, 0, 0};
    static const DWORD CUBE[11] = {8, 8, 1, 6, 0x1C, 1, 0, 0, 8, 0, 4};
    static const DWORD CUBES[11] = {8, 8, 1, 12, 0x1C, 1, 0, 0, 8, 0, 4};
    static const DWORD CUBEVIEWS[][6] = {{0x1C, 10, 0, 1, 0, 2}, {0x1C, 9, 0, 1, 0, 0}, {0x1C, 5, 0, 1, 0, 12}};
    static const DWORD SAMPLED[11] = {8, 8, 1, 1, 0x1C, 4, 0, 0, 0x28, 0, 0};
    static const DWORD LINE[8] = {8, 1, 1, 0x1C, 0, 0x28, 0, 0};
    static const DWORD VOLUME[9] = {4, 4, 4, 0, 0x1C, 0, 0x28, 0, 0};
    static const DWORD BUFFER[5] = {64, 0, 0x28, 0, 0};
    static const DWORD SRVS[][6] = {
        {0x1C, 4, 0, 0xFFFFFFFF, 0, 0}, {0x1C, 4, 1, 2, 0, 0}, {0x1C, 5, 0, 1, 1, 1}, {0x1C, 5, 1, 0xFFFFFFFF, 0, 0xFFFFFFFF},
        {0x1C, 1, 0, 4, 0, 0}, {0x1C, 9, 0, 1, 0, 0}, {0, 4, 0, 1, 0, 0}, {0x1C, 11, 0, 4, 0, 0}, {0x1C, 10, 0, 1, 0, 1},
    };
    static const DWORD RTVS[][6] = {{0x1C, 4, 0, 0, 0, 0}, {0x1C, 4, 3, 0, 0, 0}, {0x1C, 5, 1, 1, 1, 0}, {0x1C, 1, 0, 4, 0, 0}, {0, 4, 0, 0, 0, 0}};
    static const DWORD DSVS[][6] = {{0x2D, 3, 0, 0, 0, 0}, {0x2D, 3, 1, 0, 0, 0}, {0, 3, 0, 0, 0, 0}, {0x2D, 4, 0, 0, 1, 0}};
    static const DWORD BUFFERS[][6] = {{0x1C, 1, 0, 16, 0, 0}, {0x1C, 1, 4, 12, 0, 0}, {0x2, 1, 0, 4, 0, 0}};
    static const DWORD LINES[][6] = {{0x1C, 2, 0, 1, 0, 0}, {0x1C, 3, 0, 1, 0, 1}};
    static const DWORD VOLUMES[][6] = {{0x1C, 8, 0, 0xFFFFFFFF, 0, 0}, {0x1C, 8, 1, 1, 1, 0xFFFFFFFF}};
    static const DWORD RVOLUMES[][6] = {{0x1C, 8, 1, 1, 0xFFFFFFFF, 0}};
    static const DWORD MSVIEWS[][6] = {{0x1C, 6, 0, 0, 0, 0}};
    void *plane, *depth, *cube, *line, *volume, *buffer, *sampled;

    plane = texture(CREATE_TEXTURE_2D10, PLANE);
    each("srv", plane, CREATE_SRV10, SRVS, 9, 1);
    each("rtv", plane, CREATE_RTV10, RTVS, 5, 1);
    each("srv101", plane, CREATE_SRV101, SRVS, 9, 1);
    put("nores");
    viewed(CREATE_SRV10, NULL, SRVS[0], 0);
    put_value("nullout", SLOT(VIEW10, device10, CREATE_SRV10)(device10, plane, SRVS[0], NULL));
    done();
    depth = texture(CREATE_TEXTURE_2D10, DEPTH);
    each("dsv", depth, CREATE_DSV10, DSVS, 4, 1);
    cube = texture(CREATE_TEXTURE_2D10, CUBE);
    each("cube", cube, CREATE_SRV10, SRVS + 5, 1, 0);
    each("cubesrv101", cube, CREATE_SRV101, SRVS + 5, 1, 0);
    cube = texture(CREATE_TEXTURE_2D10, CUBES);
    each("cubes", cube, CREATE_SRV10, CUBEVIEWS, 3, 0);
    each("cubes101", cube, CREATE_SRV101, CUBEVIEWS, 3, 0);
    sampled = texture(CREATE_TEXTURE_2D10, SAMPLED);
    each("mssrv", sampled, CREATE_SRV10, MSVIEWS, 1, 0);
    each("msrtv", sampled, CREATE_RTV10, MSVIEWS, 1, 0);
    buffer = texture(CREATE_BUFFER10, BUFFER);
    each("buffer", buffer, CREATE_SRV10, BUFFERS, 3, 0);
    each("bufferrtv", buffer, CREATE_RTV10, BUFFERS, 2, 0);
    line = texture(CREATE_TEXTURE_1D10, LINE);
    each("line", line, CREATE_SRV10, LINES, 2, 0);
    each("linertv", line, CREATE_RTV10, LINES, 1, 0);
    volume = texture(CREATE_TEXTURE_3D10, VOLUME);
    each("volume", volume, CREATE_SRV10, VOLUMES, 2, 0);
    each("volumertv", volume, CREATE_RTV10, RVOLUMES, 1, 0);
}

typedef DWORD(WINAPI *CREATE11)(void *device, const DWORD *desc, const INITIAL *data, void **out);
typedef DWORD(WINAPI *VIEW11)(void *device, void *resource, const DWORD *desc, void **out);

static void from11(void) {
    static const DWORD PLANE[11] = {8, 8, 1, 1, 0x1B, 1, 0, 0, 0xA8, 0, 0};
    static const DWORD DEPTH[11] = {8, 8, 1, 1, 0x2D, 1, 0, 0, 0x40, 0, 0};
    static const DWORD RAW[6] = {64, 0, 8, 0, 0x20, 0};
    static const DWORD STRUCTURED[6] = {64, 0, 8, 0, 0x40, 4};
    static const struct { DWORD slot, desc[6]; } VIEWS[] = {
        {7, {0x1C, 4, 0, 1, 0, 0}}, {9, {0x1C, 4, 0, 0, 0, 0}}, {10, {0x2D, 3, 3, 0, 0, 0}}, {10, {0x2D, 3, 0, 0, 0, 0}}, {8, {0x1C, 4, 0, 0, 0, 0}}, {7, {0x27, 11, 0, 4, 1, 0}}, {7, {0, 1, 0, 16, 0, 0}}, {7, {0x27, 1, 0, 16, 0, 0}},
    };
    void *resources[4];
    DWORD i;
    open_device();
    SLOT(CREATE11, device, 5)(device, PLANE, NULL, &resources[0]);
    SLOT(CREATE11, device, 5)(device, DEPTH, NULL, &resources[1]);
    SLOT(CREATE11, device, 3)(device, RAW, NULL, &resources[2]);
    SLOT(CREATE11, device, 3)(device, STRUCTURED, NULL, &resources[3]);
    for (i = 0; i < 8; i++) {
        void *made = NULL, *face = (void *)0x11, *back = NULL, *owner = (void *)0x11;
        DWORD words[10], answer;
        void *resource = resources[VIEWS[i].slot == 10 ? 1 : i == 5 || i == 7 ? 2 : i == 6 ? 3 : 0];
        answer = SLOT(VIEW11, device, VIEWS[i].slot)(device, resource, VIEWS[i].desc, &made);
        put_value("from", i);
        put_value("make", answer);
        if (answer == 0) {
            answer = SLOT(QUERY, made, QUERY_INTERFACE)(made, &NAMES[1].iid, &face);
            put_value("hr", answer);
            if (answer == 0) {
                fill(words, sizeof words, 0xCC);
                SLOT(OUT1, face, VIEW_DESC10)(face, words);
                put_words(words, used(VIEWS[i].slot == 9 ? 1 : VIEWS[i].slot == 10 ? 2 : 0, words[1]));
                SLOT(TAKE10, face, GET_RESOURCE10)(face, &back);
                put_value("resource", back != NULL);
                put_value("same", back == resource);
                if (back != NULL) {
                    SLOT(COUNT, back, RELEASE)(back);
                }
                SLOT(OUT1, face, GET_DEVICE10)(face, &owner);
                put_value("device", (DWORD)owner != 0);
                queried(face);
                SLOT(COUNT, face, RELEASE)(face);
            }
            SLOT(COUNT, made, RELEASE)(made);
        }
        done();
    }
}

void entry(void) {
    DWORD answer;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d10view: start\r\n");
    answer = D3D10CreateDevice1(NULL, 5, NULL, 0, 0xA100, 32, &device10);
    put_value("create", answer);
    done();
    views();
    from11();
    put("d3d10view: end\r\n");
    ExitProcess(42);
}
