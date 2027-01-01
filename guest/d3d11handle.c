/*
 * Direct3D 11 の共有資源 (D3D11_RESOURCE_MISC_SHARED のハンドルと OpenSharedResource) の答えを確かめるゲスト。
 * 二つの装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11.h"

typedef DWORD(WINAPI *HANDLE_OF)(void *resource, HANDLE *out);
typedef DWORD(WINAPI *OPEN)(void *device, HANDLE shared, const IID *iid, void **out);
typedef void(WINAPI *UPDATE)(void *context, void *resource, DWORD part, const void *box, const void *data, DWORD row, DWORD slice);
typedef void(WINAPI *COPY_ALL)(void *context, void *into, void *from);
typedef DWORD(WINAPI *MAP_CALL)(void *context, void *resource, DWORD part, DWORD type, DWORD flags, MAPPED *mapped);
typedef void(WINAPI *UNMAP_CALL)(void *context, void *resource, DWORD part);
typedef void(WINAPI *CLEAR_STATE)(void *context);
typedef void(WINAPI *FLUSH)(void *context);

static const IID IID_TEXTURE = {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}};
static const IID IID_BUFFER = {0x48570b85, 0xd1ee, 0x4fcd, {0xa2, 0x50, 0xeb, 0x35, 0x07, 0x22, 0xb0, 0x37}};
static const IID IID_RESOURCE = {0xdc8e63f3, 0xd12b, 0x4952, {0xb4, 0x7b, 0x5e, 0x45, 0x02, 0x6a, 0x86, 0x2d}};
static const IID IID_SHARING = {0x035f3ab4, 0x482e, 0x4e50, {0xb4, 0x1f, 0x8a, 0x7f, 0x8b, 0xd8, 0x96, 0x0b}};

static void *first, *first_context, *second, *second_context;

enum { SIDE = 4, BGRA = 87 };

static void make_device(const char *name, void **made, void **context) {
    static const DWORD levels[] = {0xB000};
    DWORD level = 0;
    line(name, D3D11CreateDevice(NULL, 5, NULL, 0, levels, 1, 7, made, &level, context));
}

static void *texture(const char *name, DWORD usage, DWORD bind, DWORD cpu, DWORD misc) {
    DWORD desc[11] = {SIDE, SIDE, 1, 1, BGRA, 1, 0, 0, 0, 0, 0};
    void *made = NULL;
    desc[7] = usage;
    desc[8] = bind;
    desc[9] = cpu;
    desc[10] = misc;
    line(name, SLOT(MAKE_DATA, first, DEVICE3_CREATE_TEXTURE_2D)(first, desc, NULL, &made));
    return made;
}

/* `resource` の共有のハンドル。 */
static HANDLE handle_of(const char *name, void *resource) {
    void *sharing = NULL;
    HANDLE shared = (HANDLE)0x11, again = (HANDLE)0x22;
    DWORD answer;
    put(name);
    put_value("query", SLOT(QUERY, resource, QUERY_INTERFACE)(resource, &IID_SHARING, &sharing));
    answer = SLOT(HANDLE_OF, sharing, 8)(sharing, &shared);
    put_value("hr", answer);
    SLOT(HANDLE_OF, sharing, 8)(sharing, &again);
    put_value("null", shared == NULL);
    put_value("same", shared == again);
    put_value("untouched", shared == (HANDLE)0x11);
    put_value("low", (DWORD)shared & 3);
    /* 上の二つの位の値は Windows の起動ごとに変わるので、立っているかだけを出す。 */
    put_value("global", ((DWORD)shared & 0xC0000000) != 0);
    put("\r\n");
    SLOT(COUNT, sharing, RELEASE)(sharing);
    return shared;
}

/* 共有する資源を全て手放した後のハンドル。実機は 0x88760873 を返すことも、知らないハンドルの E_INVALIDARG を返すこともある。 */
static int released;

static void *open(const char *name, void *into, HANDLE shared, const IID *iid) {
    void *got = (void *)0x11;
    DWORD answer = SLOT(OPEN, into, DEVICE3_OPEN_SHARED_RESOURCE)(into, shared, iid, &got);
    put(name);
    if (released && (answer == 0x88760873u || answer == 0x80070057u)) {
        put(" hr=gone");
    } else {
        put_value("hr", answer);
    }
    put_value("null", got == NULL);
    put_value("untouched", got == (void *)0x11);
    if (answer == 0 && got != NULL) {
        put_value("count", count(got));
    }
    put("\r\n");
    return answer == 0 ? got : NULL;
}

static void drop(void *object) {
    if (object != NULL) {
        SLOT(COUNT, object, RELEASE)(object);
    }
}

static void describe(const char *name, void *resource, void *owner, HANDLE expected) {
    DWORD desc[11];
    void *made = NULL;
    HANDLE shared = NULL;
    void *sharing = NULL;
    fill(desc, sizeof desc, 0xCC);
    SLOT(DESC, resource, 10)(resource, desc);
    put(name);
    put_words(desc, 11);
    SLOT(TAKE, resource, 3)(resource, &made);
    put_value("owner", made == owner);
    if (made != NULL) {
        SLOT(COUNT, made, RELEASE)(made);
    }
    put_value("query", SLOT(QUERY, resource, QUERY_INTERFACE)(resource, &IID_SHARING, &sharing));
    if (sharing != NULL) {
        put_value("handle", SLOT(HANDLE_OF, sharing, 8)(sharing, &shared));
        put_value("matches", shared == expected);
        SLOT(COUNT, sharing, RELEASE)(sharing);
    }
    put("\r\n");
}

/* `resource` を読み返す用の資源へ写して、中身の語を出す。 */
static void look(const char *name, void *owner, void *context, void *resource) {
    static const DWORD DESC_READ[11] = {SIDE, SIDE, 1, 1, BGRA, 1, 0, USAGE_STAGING, 0, CPU_READ, 0};
    void *staging = NULL;
    MAPPED mapped = {NULL, 0, 0};
    DWORD row;
    SLOT(MAKE_DATA, owner, DEVICE3_CREATE_TEXTURE_2D)(owner, DESC_READ, NULL, &staging);
    SLOT(COPY_ALL, context, CONTEXT2_COPY_RESOURCE)(context, staging, resource);
    put(name);
    put_value("map", SLOT(MAP_CALL, context, CONTEXT2_MAP)(context, staging, 0, 1, 0, &mapped));
    for (row = 0; row < SIDE; row += 3) {
        put_words((const DWORD *)((const char *)mapped.data + row * mapped.row), SIDE);
    }
    put("\r\n");
    SLOT(UNMAP_CALL, context, CONTEXT2_UNMAP)(context, staging, 0);
    SLOT(COUNT, staging, RELEASE)(staging);
}

static void write(void *context, void *resource, DWORD value) {
    DWORD words[SIDE * SIDE];
    DWORD i;
    for (i = 0; i < SIDE * SIDE; i++) {
        words[i] = value + i;
    }
    SLOT(UPDATE, context, CONTEXT2_UPDATE_SUBRESOURCE)(context, resource, 0, NULL, words, SIDE * 4, 0);
    SLOT(FLUSH, context, CONTEXT2_FLUSH)(context);
}

/* 共有の旗を持つ説明ごとに、作る答えだけを出す。 */
static void shapes(void) {
    static const DWORD planes[][11] = {
        {SIDE, SIDE, 2, 1, BGRA, 1, 0, 0, 0x8, 0, 2},
        {SIDE, SIDE, 0, 1, BGRA, 1, 0, 0, 0x28, 0, 2},
        {SIDE, SIDE, 1, 2, BGRA, 1, 0, 0, 0x8, 0, 2},
        {SIDE, SIDE, 1, 6, BGRA, 1, 0, 0, 0x8, 0, 6},
        {SIDE, SIDE, 1, 1, BGRA, 4, 0, 0, 0x20, 0, 2},
        {SIDE, SIDE, 1, 1, 45, 1, 0, 0, 0x40, 0, 2},
        {SIDE, SIDE, 1, 1, BGRA, 1, 0, 3, 0, 0x10000, 2},
        {SIDE, SIDE, 1, 1, 71, 1, 0, 0, 0x8, 0, 2},
        {SIDE, SIDE, 0, 1, BGRA, 1, 0, 0, 0x28, 0, 3},
    };
    static const DWORD lines[][8] = {{SIDE, 1, 1, BGRA, 0, 0x8, 0, 2}};
    static const DWORD volumes[][9] = {{SIDE, SIDE, SIDE, 1, BGRA, 0, 0x8, 0, 2}};
    static const DWORD buffers[][6] = {
        {64, 0, 0x1, 0, 2, 0},
        {64, 2, 0x8, 0x10000, 2, 0},
        {64, 3, 0, 0x20000, 2, 0},
        {64, 0, 0x88, 0, 0x42, 4},
        {64, 0, 0x80, 0, 0x22, 0},
    };
    DWORD i;
    void *made;
    for (i = 0; i < sizeof planes / sizeof planes[0]; i++) {
        made = NULL;
        line("plane", SLOT(MAKE_DATA, first, DEVICE3_CREATE_TEXTURE_2D)(first, planes[i], NULL, &made));
        drop(made);
    }
    {
        static const DWORD IMMUTABLE[11] = {SIDE, SIDE, 1, 1, BGRA, 1, 0, 1, 0x8, 0, 2};
        static const DWORD WORDS[SIDE * SIDE] = {0};
        INITIAL initial = {(void *)WORDS, SIDE * 4, 0};
        made = NULL;
        line("immutable", SLOT(MAKE_DATA, first, DEVICE3_CREATE_TEXTURE_2D)(first, IMMUTABLE, &initial, &made));
        drop(made);
    }
    made = NULL;
    line("line", SLOT(MAKE_DATA, first, DEVICE3_CREATE_TEXTURE_1D)(first, lines[0], NULL, &made));
    drop(made);
    made = NULL;
    line("volume", SLOT(MAKE_DATA, first, DEVICE3_CREATE_TEXTURE_3D)(first, volumes[0], NULL, &made));
    drop(made);
    for (i = 0; i < sizeof buffers / sizeof buffers[0]; i++) {
        made = NULL;
        line("small", SLOT(MAKE_DATA, first, DEVICE3_CREATE_BUFFER)(first, buffers[i], NULL, &made));
        drop(made);
    }
}

void entry(void) {
    void *shared, *plain, *opened, *twice, *same, *buffer = NULL;
    HANDLE handle, buffered;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11handle: start\r\n");
    make_device("first", &first, &first_context);
    make_device("second", &second, &second_context);
    shared = texture("shared", 0, 0x28, 0, 2);
    plain = texture("plain", 0, 0x28, 0, 0);
    handle = handle_of("handle", shared);
    handle_of("plain.handle", plain);
    texture("dynamic", 2, 8, 0x10000, 2);
    texture("staging", USAGE_STAGING, 0, CPU_READ, 2);
    texture("unbound", 0, 0, 0, 2);
    write(first_context, shared, 0x1000);
    opened = open("open", second, handle, &IID_TEXTURE);
    describe("opened", opened, second, handle);
    describe("original", shared, first, handle);
    look("second.reads", second, second_context, opened);
    write(second_context, opened, 0x2000);
    look("first.reads", first, first_context, shared);
    twice = open("twice", second, handle, &IID_TEXTURE);
    put("twice");
    put_value("same", twice == opened);
    put("\r\n");
    same = open("own", first, handle, &IID_TEXTURE);
    put("own");
    put_value("same", same == shared);
    put("\r\n");
    drop(open("resource.iid", second, handle, &IID_RESOURCE));
    drop(open("sharing.iid", second, handle, &IID_SHARING));
    open("buffer.iid", second, handle, &IID_BUFFER);
    open("nothing.iid", second, handle, &IID_NOTHING);
    open("null.handle", second, NULL, &IID_TEXTURE);
    open("bogus.handle", second, (HANDLE)0x1234, &IID_TEXTURE);
    put("null.out");
    put_value("hr", SLOT(OPEN, second, DEVICE3_OPEN_SHARED_RESOURCE)(second, handle, &IID_TEXTURE, NULL));
    put("\r\n");
    line("release.original", SLOT(COUNT, shared, RELEASE)(shared));
    if (same != NULL) {
        line("release.own", SLOT(COUNT, same, RELEASE)(same));
    }
    look("after.release", second, second_context, opened);
    drop(open("after.open", second, handle, &IID_TEXTURE));
    line("release.opened", SLOT(COUNT, opened, RELEASE)(opened));
    drop(open("one.left", second, handle, &IID_TEXTURE));
    if (twice != NULL) {
        line("release.twice", SLOT(COUNT, twice, RELEASE)(twice));
    }
    /* D3D11 は資源の破棄を遅らせる。最後の参照を手放した後、両方の文脈の口を空にして Flush し、破棄を確定させる。 */
    SLOT(CLEAR_STATE, first_context, CONTEXT2_CLEAR_STATE)(first_context);
    SLOT(CLEAR_STATE, second_context, CONTEXT2_CLEAR_STATE)(second_context);
    SLOT(FLUSH, first_context, CONTEXT2_FLUSH)(first_context);
    SLOT(FLUSH, second_context, CONTEXT2_FLUSH)(second_context);
    released = 1;
    drop(open("all.gone", second, handle, &IID_TEXTURE));
    released = 0;
    shared = texture("later", 0, 0x28, 0, 2);
    {
        HANDLE later = handle_of("later.handle", shared);
        put("later");
        put_value("reused", later == handle);
        put("\r\n");
    }
    {
        DWORD buffers[6] = {64, 0, 8, 0, 2, 0};
        line("buffer", SLOT(MAKE_DATA, first, DEVICE3_CREATE_BUFFER)(first, buffers, NULL, &buffer));
    }
    if (buffer != NULL) {
        buffered = handle_of("buffer.handle", buffer);
        open("buffer.open", second, buffered, &IID_BUFFER);
    }
    shapes();
    put("d3d11handle: end\r\n");
    ExitProcess(42);
}
