/*
 * Direct3D 11 の錠付きの共有資源 (D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX と IDXGIKeyedMutex) の答えを確かめるゲスト。
 * 二つの装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11.h"

typedef DWORD(WINAPI *HANDLE_OF)(void *resource, HANDLE *out);
typedef DWORD(WINAPI *OPEN)(void *device, HANDLE shared, const IID *iid, void **out);
typedef void(WINAPI *UPDATE)(void *context, void *resource, DWORD part, const void *box, const void *data, DWORD row, DWORD slice);
typedef void(WINAPI *COPY_ALL)(void *context, void *into, void *from);
typedef DWORD(WINAPI *MAP_CALL)(void *context, void *resource, DWORD part, DWORD type, DWORD flags, MAPPED *mapped);
typedef void(WINAPI *UNMAP_CALL)(void *context, void *resource, DWORD part);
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

static void *open(const char *name, void *into, HANDLE shared, const IID *iid) {
    void *got = (void *)0x11;
    DWORD answer = SLOT(OPEN, into, DEVICE3_OPEN_SHARED_RESOURCE)(into, shared, iid, &got);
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

static void drop(void *object) {
    if (object != NULL) {
        SLOT(COUNT, object, RELEASE)(object);
    }
}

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

static const IID IID_KEYED = {0x9d8e1289, 0xd7b3, 0x465f, {0x81, 0x26, 0x25, 0x0e, 0x34, 0x9a, 0xf8, 0x5d}};

typedef DWORD(WINAPI *ACQUIRE)(void *mutex, DWORD low, DWORD high, DWORD wait);
typedef DWORD(WINAPI *RELEASE_KEY)(void *mutex, DWORD low, DWORD high);
typedef DWORD(WINAPI *ROUTINE)(void *arg);
IMPORT HANDLE WINAPI CreateThread(void *security, DWORD stack, ROUTINE start, void *arg, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE object, DWORD ms);
IMPORT void WINAPI Sleep(DWORD ms);

static void acquire(const char *name, void *mutex, DWORD key, DWORD wait) {
    line(name, SLOT(ACQUIRE, mutex, 8)(mutex, key, 0, wait));
}

static void release(const char *name, void *mutex, DWORD key) {
    line(name, SLOT(RELEASE_KEY, mutex, 9)(mutex, key, 0));
}

static void *keyed(const char *name, void *resource) {
    void *mutex = NULL;
    put(name);
    put_value("hr", SLOT(QUERY, resource, QUERY_INTERFACE)(resource, &IID_KEYED, &mutex));
    put_value("null", mutex == NULL);
    put("\r\n");
    return mutex;
}

static void *their_mutex;
static DWORD waited;

static DWORD WINAPI waiter(void *arg) {
    (void)arg;
    waited = SLOT(ACQUIRE, their_mutex, 8)(their_mutex, 7, 0, 0xFFFFFFFF);
    return 0;
}

typedef void(WINAPI *CLEAR)(void *context, void *view, const float *color);
typedef void(WINAPI *COPY_REGION)(void *context, void *into, DWORD part, DWORD x, DWORD y, DWORD z, void *from, DWORD from_part, const void *box);

/* 錠を持たない装置の命令が、錠付きの資源を変えるか。 */
static void unheld(void) {
    static const DWORD PLAIN[11] = {SIDE, SIDE, 1, 1, BGRA, 1, 0, 0, 0x28, 0, 0};
    static const DWORD STAGED[11] = {SIDE, SIDE, 1, 1, BGRA, 1, 0, USAGE_STAGING, 0, 0x30000, 0x100};
    static const float RED[4] = {1.0f, 0.0f, 0.0f, 1.0f};
    void *keyed_one, *plain_one = NULL, *view = NULL, *mutex, *staged = NULL;
    MAPPED mapped = {NULL, 0, 0};
    keyed_one = texture("unheld", 0, 0x28, 0, 0x100);
    mutex = keyed("unheld.mutex", keyed_one);
    acquire("unheld.acquire", mutex, 0, 0);
    write(first_context, keyed_one, 0x4000);
    release("unheld.release", mutex, 0);
    line("view", SLOT(MAKE_VIEW, first, DEVICE3_CREATE_RENDER_TARGET_VIEW)(first, keyed_one, NULL, &view));
    SLOT(CLEAR, first_context, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(first_context, view, RED);
    write(first_context, keyed_one, 0x5000);
    line("plain", SLOT(MAKE_DATA, first, DEVICE3_CREATE_TEXTURE_2D)(first, PLAIN, NULL, &plain_one));
    write(first_context, plain_one, 0x6000);
    SLOT(COPY_REGION, first_context, CONTEXT2_COPY_SUBRESOURCE_REGION)(first_context, keyed_one, 0, 0, 0, 0, plain_one, 0, NULL);
    SLOT(COPY_ALL, first_context, CONTEXT2_COPY_RESOURCE)(first_context, plain_one, keyed_one);
    look("copied.out", first, first_context, plain_one);
    acquire("unheld.again", mutex, 0, 0);
    look("kept", first, first_context, keyed_one);
    release("unheld.done", mutex, 0);
    line("staged", SLOT(MAKE_DATA, first, DEVICE3_CREATE_TEXTURE_2D)(first, STAGED, NULL, &staged));
    put("staged.map");
    put_value("hr", SLOT(MAP_CALL, first_context, CONTEXT2_MAP)(first_context, staged, 0, 3, 0, &mapped));
    put_value("null", mapped.data == NULL);
    put("\r\n");
}

void entry(void) {
    void *shared, *plain, *opened = NULL, *mine, *theirs, *ordinary;
    void *sharing = NULL;
    HANDLE handle = NULL, thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11keyed: start\r\n");
    make_device("first", &first, &first_context);
    make_device("second", &second, &second_context);
    shared = texture("shared", 0, 0x28, 0, 0x100);
    texture("both", 0, 0x28, 0, 0x102);
    texture("dynamic", 2, 8, 0x10000, 0x100);
    texture("staging", USAGE_STAGING, 0, CPU_READ, 0x100);
    plain = texture("plain", 0, 0x28, 0, 2);
    ordinary = keyed("plain.mutex", plain);
    mine = keyed("mine", shared);
    put("query");
    put_value("hr", SLOT(QUERY, shared, QUERY_INTERFACE)(shared, &IID_SHARING, &sharing));
    put_value("handle", SLOT(HANDLE_OF, sharing, 8)(sharing, &handle));
    put_value("null", handle == NULL);
    put_value("low", (DWORD)handle & 3);
    put("\r\n");
    open("open", second, handle, &IID_TEXTURE);
    SLOT(OPEN, second, DEVICE3_OPEN_SHARED_RESOURCE)(second, handle, &IID_TEXTURE, &opened);
    theirs = keyed("theirs", opened);

    release("release.unowned", mine, 0);
    acquire("acquire.wrong", mine, 1, 0);
    acquire("acquire.first", mine, 0, 0);
    acquire("acquire.again", mine, 0, 0);
    acquire("theirs.while.held", theirs, 0, 0);
    release("theirs.release.unowned", theirs, 1);
    write(first_context, shared, 0x1000);
    look("second.unowned", second, second_context, opened);
    release("release.to.one", mine, 1);
    acquire("mine.wrong.key", mine, 0, 0);
    acquire("theirs.one", theirs, 1, 0);
    look("second.reads", second, second_context, opened);
    write(second_context, opened, 0x2000);
    release("theirs.release", theirs, 2);
    look("first.unowned", first, first_context, shared);
    write(first_context, shared, 0x3000);
    acquire("mine.two", mine, 2, 10);
    look("first.reads", first, first_context, shared);
    acquire("theirs.timeout", theirs, 2, 10);

    their_mutex = theirs;
    waited = 0x1234;
    thread = CreateThread(NULL, 0, waiter, NULL, 0, NULL);
    Sleep(50);
    line("before.release", waited);
    release("release.seven", mine, 7);
    WaitForSingleObject(thread, 0xFFFFFFFF);
    line("woken", waited);
    release("waiter.release", theirs, 0);

    acquire("big.key", mine, 0, 0);
    line("release.high", SLOT(RELEASE_KEY, mine, 9)(mine, 5, 1));
    acquire("low.only", mine, 5, 0);
    line("acquire.high", SLOT(ACQUIRE, mine, 8)(mine, 5, 1, 0));

    drop(sharing);
    drop(mine);
    line("release.holder", SLOT(COUNT, shared, RELEASE)(shared));
    acquire("after.holder.gone", theirs, 5, 0);
    release("after.release", theirs, 0);
    unheld();
    put("d3d11keyed: end\r\n");
    ExitProcess(42);
}
