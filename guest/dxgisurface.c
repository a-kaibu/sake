/*
 * IDXGISurface2: 説明 (GetDesc)・写し (Map・Unmap)・元の資源 (GetResource)・切り出した面 (IDXGIResource1::CreateSubresourceSurface)。
 */
#include "d3d11.h"

static const IID IID_SURFACE = {0xcafcb56c, 0x6ac3, 0x4889, {0xbf, 0x47, 0x9e, 0x23, 0xbb, 0xd2, 0x60, 0xec}};
static const IID IID_SURFACE2 = {0xaba496dd, 0xb617, 0x4cb8, {0xa8, 0x66, 0xbc, 0x44, 0xd7, 0xeb, 0x1f, 0xa2}};
static const IID IID_RESOURCE1 = {0x30961379, 0x4609, 0x4a41, {0x99, 0x8e, 0x54, 0xfe, 0x56, 0x7e, 0xe0, 0xc1}};
static const IID IID_TEXTURE2D = {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}};
static const IID IID_D3D11_RESOURCE = {0xdc8e63f3, 0xd12b, 0x4952, {0xb4, 0x7b, 0x5e, 0x45, 0x02, 0x6a, 0x86, 0x2d}};

typedef DWORD(WINAPI *MAP2)(void *object, void *out, DWORD flags);
typedef DWORD(WINAPI *CUT)(void *object, DWORD index, void **out);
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
        put_value("pitch", got.data == NULL ? 0 : 0);
        put_value("row", (DWORD)got.data);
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
    for (flags = 0; flags < 10; flags++) {
        mapped("map", surface, flags, 2);
    }
    whole("resource", surface, &IID_TEXTURE2D, texture);
    whole("resource.base", surface, &IID_D3D11_RESOURCE, texture);
    whole("resource.unknown", surface, &IID_UNKNOWN, texture);
    whole("resource.nothing", surface, &IID_NOTHING, texture);
    SLOT(COUNT, surface, RELEASE)(surface);
}

static void cut(void *texture, DWORD slices) {
    void *resource = NULL;
    DWORD i, before;
    SLOT(QUERY, texture, QUERY_INTERFACE)(texture, &IID_RESOURCE1, &resource);
    before = count(texture);
    for (i = 0; i <= slices; i++) {
        void *surface = (void *)0x11, *again = NULL;
        DWORD answer;
        SetLastError(1234u);
        answer = SLOT(CUT, resource, DXGI_RESOURCE1_CREATE_SUBRESOURCE_SURFACE)(resource, i, &surface);
        put("cut");
        put_value("index", i);
        put_value("hr", answer);
        put_value("null", surface == NULL);
        put_value("error", GetLastError());
        if (answer != 0) {
            done();
            continue;
        }
        put_value("count", count(surface));
        put_value("texture", count(texture) - before);
        SLOT(CUT, resource, DXGI_RESOURCE1_CREATE_SUBRESOURCE_SURFACE)(resource, i, &again);
        put_value("same", again == surface);
        SLOT(COUNT, again, RELEASE)(again);
        done();
        described("cut.desc", surface);
        whole("cut.resource", surface, &IID_TEXTURE2D, texture);
        ask("surface", surface, &IID_SURFACE);
        ask("resource1", surface, &IID_RESOURCE1);
        ask("texture2d", surface, &IID_TEXTURE2D);
        ask("base", surface, &IID_D3D11_RESOURCE);
        ask("unknown", surface, &IID_UNKNOWN);
        put("cut.release");
        put_value("left", SLOT(COUNT, surface, RELEASE)(surface));
        put_value("texture", count(texture) - before);
        done();
    }
    SLOT(COUNT, resource, RELEASE)(resource);
}

void entry(void) {
    void *texture;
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
    texture = plane(4, 4, 3, 28, USAGE_DEFAULT, BIND_SRV, 0);
    cut(texture, 3);
    texture = plane(4, 4, 1, 28, USAGE_DEFAULT, BIND_SRV, 0);
    cut(texture, 1);

    ExitProcess(42);
}
