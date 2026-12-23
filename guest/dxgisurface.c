/*
 * IDXGISurface2: 説明 (GetDesc)・写し (Map・Unmap)・元の資源 (GetResource)。
 */
#include "d3d11.h"

static const IID IID_SURFACE = {0xcafcb56c, 0x6ac3, 0x4889, {0xbf, 0x47, 0x9e, 0x23, 0xbb, 0xd2, 0x60, 0xec}};
static const IID IID_SURFACE2 = {0xaba496dd, 0xb617, 0x4cb8, {0xa8, 0x66, 0xbc, 0x44, 0xd7, 0xeb, 0x1f, 0xa2}};
static const IID IID_TEXTURE2D = {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}};
static const IID IID_D3D11_RESOURCE = {0xdc8e63f3, 0xd12b, 0x4952, {0xb4, 0x7b, 0x5e, 0x45, 0x02, 0x6a, 0x86, 0x2d}};

typedef DWORD(WINAPI *MAP2)(void *object, void *out, DWORD flags);
typedef DWORD(WINAPI *WHOLE)(void *object, const IID *iid, void **out, DWORD *index);

static unsigned char bytes[4096];

static void *plane(DWORD width, DWORD height, DWORD slices, DWORD format, DWORD usage, DWORD bind, DWORD cpu) {
    const DWORD desc[] = {width, height, 1, slices, format, 1, 0, usage, bind, cpu, 0};
    static INITIAL data[8];
    void *made = NULL;
    DWORD i, answer;
    for (i = 0; i < 8; i++) {
        data[i].memory = bytes + i * 16;
        data[i].pitch = 64;
        data[i].slice = 256;
    }
    answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, data, &made);
    if (answer != 0) {
        line("texture", answer);
    }
    return made;
}

static void described(const char *name, void *surface) {
    static DWORD desc[8];
    fill(desc, sizeof desc, 0xCC);
    SetLastError(1234u);
    put(name);
    put_value("hr", SLOT(GET, surface, DXGI_SURFACE2_GET_DESC)(surface, desc));
    put_words(desc, 6);
    put_value("error", GetLastError());
    done();
}

static void mapped(const char *name, void *surface, DWORD flags, DWORD height) {
    MAPPED got = {(void *)0x11, 0x22, 0x33};
    DWORD answer, i;
    SetLastError(1234u);
    answer = SLOT(MAP2, surface, DXGI_SURFACE2_MAP)(surface, &got, flags);
    put(name);
    put_value("flags", flags);
    put_value("hr", answer);
    put_value("error", GetLastError());
    if (answer != 0) {
        put_value("pitch", (DWORD)got.data);
        put_value("bits", got.row);
        done();
        return;
    }
    put_value("pitch", (DWORD)got.data);
    if (flags & 1) {
        for (i = 0; i < height; i++) {
            put_words((const DWORD *)(got.row + i * (DWORD)got.data), 2);
        }
    }
    put_value("again", SLOT(MAP2, surface, DXGI_SURFACE2_MAP)(surface, &got, flags));
    put_value("unmap", SLOT(COUNT, surface, DXGI_SURFACE2_UNMAP)(surface));
    put_value("twice", SLOT(COUNT, surface, DXGI_SURFACE2_UNMAP)(surface));
    done();
}

static void whole(const char *name, void *surface, const IID *iid, void *texture) {
    void *got = (void *)0x11;
    DWORD index = 0xCCCCCCCC, answer;
    SetLastError(1234u);
    answer = SLOT(WHOLE, surface, DXGI_SURFACE2_GET_RESOURCE)(surface, iid, &got, &index);
    put(name);
    put_value("hr", answer);
    put_value("index", index);
    put_value("same", got == texture);
    put_value("null", got == NULL);
    put_value("error", GetLastError());
    put_value("count", count(texture));
    done();
    if (answer == 0) {
        SLOT(COUNT, got, RELEASE)(got);
    }
}

static void surfaces(const char *name, void *texture, DWORD usage) {
    void *surface = NULL;
    DWORD flags, answer;
    if (texture == NULL) {
        return;
    }
    line(name, usage);
    answer = SLOT(QUERY, texture, QUERY_INTERFACE)(texture, &IID_SURFACE2, &surface);
    line("query", answer);
    if (answer != 0) {
        return;
    }
    described("desc", surface);
    line("unmap", SLOT(COUNT, surface, DXGI_SURFACE2_UNMAP)(surface));
    for (flags = 0; flags < 16; flags++) {
        mapped("map", surface, flags, 2);
    }
    whole("resource", surface, &IID_TEXTURE2D, texture);
    whole("resource.base", surface, &IID_D3D11_RESOURCE, texture);
    whole("resource.unknown", surface, &IID_UNKNOWN, texture);
    whole("resource.nothing", surface, &IID_NOTHING, texture);
    SLOT(COUNT, surface, RELEASE)(surface);
}

/* 標本の多い面と、区画の形の面。 */
static void shapes(void) {
    static const DWORD many[] = {6, 5, 1, 1, 28, 4, 0, USAGE_DEFAULT, BIND_RTV, 0, 0};
    static const DWORD block[] = {8, 8, 1, 1, 71, 1, 0, USAGE_STAGING, 0, CPU_READ, 0};
    void *made = NULL, *surface = NULL;
    line("many", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, many, NULL, &made));
    line("many.query", SLOT(QUERY, made, QUERY_INTERFACE)(made, &IID_SURFACE, &surface));
    described("many.desc", surface);
    mapped("many.map", surface, 1, 0);
    line("block", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, block, NULL, &made));
    line("block.query", SLOT(QUERY, made, QUERY_INTERFACE)(made, &IID_SURFACE, &surface));
    described("block.desc", surface);
    mapped("block.map", surface, 1, 2);
}

/* テクスチャでない資源と、シェーダの見え方の面。 */
static void others(void) {
    static const DWORD buffer[] = {64, USAGE_DEFAULT, BIND_SRV, 0, 0, 0}, line1[] = {8, 1, 1, 28, USAGE_STAGING, 0, CPU_READ, 0};
    void *made = NULL, *surface = NULL, *texture = plane(4, 4, 1, 28, USAGE_DEFAULT, BIND_SRV, 0);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, buffer, NULL, &made);
    line("buffer", SLOT(QUERY, made, QUERY_INTERFACE)(made, &IID_SURFACE2, &surface));
    described("buffer.desc", surface);
    mapped("buffer.map", surface, 1, 0);
    whole("buffer.resource", surface, &IID_D3D11_RESOURCE, made);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_1D)(device, line1, NULL, &made);
    line("line", SLOT(QUERY, made, QUERY_INTERFACE)(made, &IID_SURFACE2, &surface));
    described("line.desc", surface);
    mapped("line.map", surface, 1, 1);
    whole("line.resource", surface, &IID_D3D11_RESOURCE, made);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture, NULL, &made);
    line("view", SLOT(QUERY, made, QUERY_INTERFACE)(made, &IID_SURFACE, &surface));
    described("view.desc", surface);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof bytes; i++) {
        bytes[i] = (unsigned char)(i * 7 + (i >> 8));
    }
    open_device();
    surfaces("staging.both", plane(4, 4, 1, 28, USAGE_STAGING, 0, CPU_READ | CPU_WRITE), USAGE_STAGING);
    surfaces("staging.read", plane(4, 4, 1, 28, USAGE_STAGING, 0, CPU_READ), USAGE_STAGING);
    surfaces("staging.write", plane(4, 4, 1, 28, USAGE_STAGING, 0, CPU_WRITE), USAGE_STAGING);
    surfaces("dynamic", plane(4, 4, 1, 87, USAGE_DYNAMIC, BIND_SRV, CPU_WRITE), USAGE_DYNAMIC);
    surfaces("default", plane(5, 3, 1, 28, USAGE_DEFAULT, BIND_SRV, 0), USAGE_DEFAULT);
    surfaces("immutable", plane(4, 4, 1, 28, USAGE_IMMUTABLE, BIND_SRV, 0), USAGE_IMMUTABLE);
    shapes();
    others();
    ExitProcess(42);
}
