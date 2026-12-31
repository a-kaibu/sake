/*
 * Direct3D 10 の装置の共有資源: ID3D10Device1::OpenSharedResource と、Direct3D 11 との間の受け渡しの答え。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11.h"

IMPORT DWORD WINAPI D3D10CreateDevice1(void *adapter, DWORD type, void *software, DWORD flags, DWORD level, DWORD sdk, void **out_device);

enum { CREATE_TEXTURE_2D10 = 73, OPEN_SHARED10 = 95, COPY_RESOURCE10 = 33, UPDATE10 = 34, FLUSH10 = 70, DESC10 = 12, MAP10 = 10, UNMAP10 = 11, GET_DEVICE10 = 3 };
enum { SIDE = 4, RGBA = 28 };

typedef DWORD(WINAPI *HANDLE_OF)(void *resource, HANDLE *out);
typedef DWORD(WINAPI *OPEN)(void *device, HANDLE shared, const IID *iid, void **out);
typedef DWORD(WINAPI *CREATE10)(void *device, const DWORD *desc, const void *data, void **out);
typedef void(WINAPI *OUT1)(void *object, void *out);
typedef void(WINAPI *UPDATE)(void *device, void *resource, DWORD part, const void *box, const void *data, DWORD row, DWORD slice);
typedef void(WINAPI *COPY_ALL)(void *device, void *into, void *from);
typedef DWORD(WINAPI *MAP_TEXTURE)(void *object, DWORD sub, DWORD type, DWORD flags, MAPPED *out);
typedef void(WINAPI *UNMAP_TEXTURE)(void *object, DWORD sub);
typedef void(WINAPI *FLUSH_DEVICE)(void *device);

static const IID IID_SHARING = {0x035f3ab4, 0x482e, 0x4e50, {0xb4, 0x1f, 0x8a, 0x7f, 0x8b, 0xd8, 0x96, 0x0b}};
static const IID IID_TEXTURE11 = {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}};

static void *first, *second, *third, *third_context;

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


static void drop(void *object) {
    if (object != NULL) {
        SLOT(COUNT, object, RELEASE)(object);
    }
}

static void *texture(const char *name, void *device, DWORD usage, DWORD bind, DWORD misc) {
    DWORD desc[11] = {SIDE, SIDE, 1, 1, RGBA, 1, 0, 0, 0, 0, 0};
    void *made = NULL;
    desc[7] = usage;
    desc[8] = bind;
    desc[10] = misc;
    line(name, SLOT(CREATE10, device, CREATE_TEXTURE_2D10)(device, desc, NULL, &made));
    return made;
}

static HANDLE handle_of(const char *name, void *resource) {
    void *sharing = NULL;
    HANDLE shared = (HANDLE)0x11, again = (HANDLE)0x22;
    put(name);
    put_value("query", SLOT(QUERY, resource, QUERY_INTERFACE)(resource, &IID_SHARING, &sharing));
    put_value("hr", SLOT(HANDLE_OF, sharing, 8)(sharing, &shared));
    SLOT(HANDLE_OF, sharing, 8)(sharing, &again);
    put_value("null", shared == NULL);
    put_value("same", shared == again);
    put("\r\n");
    SLOT(COUNT, sharing, RELEASE)(sharing);
    return shared;
}

static void *open10(const char *name, void *into, HANDLE shared, const IID *iid) {
    void *got = (void *)0x11;
    DWORD answer = SLOT(OPEN, into, OPEN_SHARED10)(into, shared, iid, &got);
    put(name);
    put_value("hr", answer);
    put_value("null", got == NULL);
    put_value("untouched", got == (void *)0x11);
    if (answer == 0 && got != NULL) {
        put_value("count", count(got));
    }
    put("\r\n");
    return answer == 0 ? got : NULL;
}

static void described(const char *name, void *made, void *device) {
    DWORD desc[11];
    void *owner = NULL;
    HANDLE shared = NULL;
    void *sharing = NULL;
    DWORD i;
    fill(desc, sizeof desc, 0xCC);
    SLOT(OUT1, made, DESC10)(made, desc);
    put(name);
    put_words(desc, 11);
    SLOT(OUT1, made, GET_DEVICE10)(made, &owner);
    put_value("device", owner == device);
    drop(owner);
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
    if (SLOT(QUERY, made, QUERY_INTERFACE)(made, &IID_SHARING, &sharing) == 0) {
        put_value("handle", SLOT(HANDLE_OF, sharing, 8)(sharing, &shared));
        put_value("null", shared == NULL);
        SLOT(COUNT, sharing, RELEASE)(sharing);
    }
    put("\r\n");
}

static void look(const char *name, void *device, void *resource) {
    static const DWORD DESC_READ[11] = {SIDE, SIDE, 1, 1, RGBA, 1, 0, USAGE_STAGING, 0, CPU_READ, 0};
    void *staging = NULL;
    MAPPED mapped = {NULL, 0, 0};
    DWORD row;
    SLOT(CREATE10, device, CREATE_TEXTURE_2D10)(device, DESC_READ, NULL, &staging);
    SLOT(COPY_ALL, device, COPY_RESOURCE10)(device, staging, resource);
    put(name);
    put_value("map", SLOT(MAP_TEXTURE, staging, MAP10)(staging, 0, 1, 0, &mapped));
    for (row = 0; row < SIDE; row += 3) {
        put_words((const DWORD *)((const char *)mapped.data + row * mapped.row), SIDE);
    }
    put("\r\n");
    SLOT(UNMAP_TEXTURE, staging, UNMAP10)(staging, 0);
    drop(staging);
}

static void write(void *device, void *resource, DWORD value) {
    DWORD words[SIDE * SIDE];
    DWORD i;
    for (i = 0; i < SIDE * SIDE; i++) {
        words[i] = value + i;
    }
    SLOT(UPDATE, device, UPDATE10)(device, resource, 0, NULL, words, SIDE * 4, 0);
    SLOT(FLUSH_DEVICE, device, FLUSH10)(device);
}

void entry(void) {
    static const DWORD levels[] = {0xB000};
    DWORD level = 0;
    void *shared, *plain, *opened, *twice, *own, *eleven, *crossed;
    HANDLE handle, other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d10shared: start\r\n");
    line("first", D3D10CreateDevice1(NULL, 5, NULL, 0, 0xA100, 32, &first));
    line("second", D3D10CreateDevice1(NULL, 5, NULL, 0, 0xA100, 32, &second));
    line("third", D3D11CreateDevice(NULL, 5, NULL, 0, levels, 1, 7, &third, &level, &third_context));
    shared = texture("shared", first, 0, 0x28, 2);
    plain = texture("plain", first, 0, 0x28, 0);
    handle = handle_of("handle", shared);
    handle_of("plain.handle", plain);
    write(first, shared, 0x1000);
    opened = open10("open", second, handle, &NAMES[5].iid);
    described("opened", opened, second);
    described("original", shared, first);
    look("second.reads", second, opened);
    write(second, opened, 0x2000);
    look("first.reads", first, shared);
    twice = open10("twice", second, handle, &NAMES[5].iid);
    put("twice");
    put_value("same", twice == opened);
    put("\r\n");
    own = open10("own", first, handle, &NAMES[5].iid);
    put("own");
    put_value("same", own == shared);
    put("\r\n");
    drop(open10("resource.iid", second, handle, &NAMES[2].iid));
    drop(open10("unknown.iid", second, handle, &NAMES[0].iid));
    drop(open10("sharing.iid", second, handle, &NAMES[11].iid));
    drop(open10("surface.iid", second, handle, &NAMES[12].iid));
    drop(open10("tex2d11.iid", second, handle, &IID_TEXTURE11));
    open10("buffer.iid", second, handle, &NAMES[2 + 0].iid);
    open10("nothing.iid", second, handle, &IID_NOTHING);
    open10("null.handle", second, NULL, &NAMES[5].iid);
    open10("bogus.handle", second, (HANDLE)0x1234, &NAMES[5].iid);
    put("null.out");
    put_value("hr", SLOT(OPEN, second, OPEN_SHARED10)(second, handle, &NAMES[5].iid, NULL));
    put("\r\n");
    eleven = NULL;
    line("eleven.open", SLOT(OPEN, third, DEVICE3_OPEN_SHARED_RESOURCE)(third, handle, &IID_TEXTURE11, &eleven));
    line("eleven.ten", SLOT(OPEN, third, DEVICE3_OPEN_SHARED_RESOURCE)(third, handle, &NAMES[5].iid, &crossed));
    {
        DWORD desc[11] = {SIDE, SIDE, 1, 1, RGBA, 1, 0, 0, 0x28, 0, 2};
        void *made = NULL;
        line("eleven.made", SLOT(MAKE_DATA, third, DEVICE3_CREATE_TEXTURE_2D)(third, desc, NULL, &made));
        other = handle_of("eleven.handle", made);
        crossed = open10("from.eleven", second, other, &NAMES[5].iid);
        if (crossed != NULL) {
            described("crossed", crossed, second);
        }
        drop(crossed);
        drop(open10("from.eleven.resource11", second, other, &NAMES[8].iid));
    }
    line("release.original", SLOT(COUNT, shared, RELEASE)(shared));
    drop(own);
    look("after.release", second, opened);
    drop(open10("after.open", second, handle, &NAMES[5].iid));
    drop(eleven);
    drop(opened);
    drop(twice);
    SLOT(FLUSH_DEVICE, first, FLUSH10)(first);
    SLOT(FLUSH_DEVICE, second, FLUSH10)(second);
    drop(open10("all.gone", second, handle, &NAMES[5].iid));
    put("d3d10shared: end\r\n");
    ExitProcess(42);
}
