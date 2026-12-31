/*
 * Direct3D 11 の NT ハンドルの共有 (IDXGIResource1::CreateSharedHandle と ID3D11Device1::OpenSharedResource1・ByName) の答えを確かめるゲスト。
 * 二つの装置は「Microsoft Basic Render Driver」。ハンドルの値は起動ごとに変わるので出さない。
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

typedef DWORD(WINAPI *MAKE_SHARED)(void *resource, const void *security, DWORD access, const unsigned short *name, HANDLE *out);
typedef DWORD(WINAPI *OPEN_NAMED)(void *device, const unsigned short *name, DWORD access, const IID *iid, void **out);

typedef DWORD(WINAPI *ACQUIRE)(void *mutex, unsigned long long key, DWORD milliseconds);
typedef DWORD(WINAPI *RELEASE_SYNC)(void *mutex, unsigned long long key);

IMPORT int WINAPI CloseHandle(HANDLE object);
IMPORT int WINAPI DuplicateHandle(HANDLE from, HANDLE object, HANDLE into, HANDLE *made, DWORD access, int inherit, DWORD options);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI CreateEventA(void *security, int manual, int initial, const char *name);
IMPORT HANDLE WINAPI OpenEventA(DWORD access, int inherit, const char *name);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE object, DWORD milliseconds);
IMPORT int WINAPI GetHandleInformation(HANDLE object, DWORD *flags);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD code);

static const IID IID_TEXTURE = {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}};
static const IID IID_RESOURCE = {0xdc8e63f3, 0xd12b, 0x4952, {0xb4, 0x7b, 0x5e, 0x45, 0x02, 0x6a, 0x86, 0x2d}};
static const IID IID_SHARING1 = {0x30961379, 0x4609, 0x4a41, {0x99, 0x8e, 0x54, 0xfe, 0x56, 0x7e, 0xe0, 0xc1}};
static const IID IID_DEVICE1 = {0xa04bfb29, 0x08ef, 0x43d6, {0xa4, 0x9c, 0xa9, 0xbd, 0xbd, 0xcb, 0xe6, 0x86}};
static const IID IID_MUTEX = {0x9d8e1289, 0xd7b3, 0x465f, {0x81, 0x26, 0x25, 0x0e, 0x34, 0x9a, 0xf8, 0x5d}};

enum { RESOURCE_SHARED_HANDLE = 8, RESOURCE_CREATE_SHARED = 13, SHARED = 0x2, KEYED = 0x100, NT = 0x800 };
enum { READ_ACCESS = 0x80000000u, WRITE_ACCESS = 1 };

static const unsigned short GLOBAL[] = {'G', 'l', 'o', 'b', 'a', 'l', '\\', 's', 'a', 'k', 'e', '_', 'g', 0};
static const unsigned short RIGHTS[] = {'s', 'a', 'k', 'e', '_', 'r', 'i', 'g', 'h', 't', 's', 0};
static const unsigned short NAME[] = {'s', 'a', 'k', 'e', '_', 'n', 't', 0};
static const unsigned short UPPER[] = {'S', 'A', 'K', 'E', '_', 'N', 'T', 0};
static const unsigned short OTHER[] = {'s', 'a', 'k', 'e', '_', 'n', 'o', 0};
static const unsigned short LOCAL[] = {'L', 'o', 'c', 'a', 'l', '\\', 's', 'a', 'k', 'e', '_', 'n', 't', 0};
static const unsigned short SLASHED[] = {'s', 'a', 'k', 'e', '\\', 'n', 't', 0};
static const unsigned short EMPTY[] = {0};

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

static void drop(void *object) {
    if (object != NULL) {
        SLOT(COUNT, object, RELEASE)(object);
    }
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


/* `resource` の共有の面 (IDXGIResource1)。 */
static void *sharing_of(const char *name, void *resource) {
    void *sharing = NULL;
    line(name, SLOT(QUERY, resource, QUERY_INTERFACE)(resource, &IID_SHARING1, &sharing));
    return sharing;
}

static HANDLE make(const char *name, void *sharing, const void *security, DWORD access, const unsigned short *title) {
    HANDLE made = (HANDLE)0x11;
    DWORD answer;
    SetLastError(0x77);
    answer = SLOT(MAKE_SHARED, sharing, RESOURCE_CREATE_SHARED)(sharing, security, access, title, &made);
    put(name);
    put_value("hr", answer);
    put_value("error", GetLastError());
    put_value("null", made == NULL);
    put_value("untouched", made == (HANDLE)0x11);
    if (answer == 0) {
        put_value("low", (DWORD)made & 3);
        put_value("global", ((DWORD)made & 0xC0000000) != 0);
    }
    put("\r\n");
    return answer == 0 ? made : NULL;
}

static void *got_of(const char *name, DWORD answer, void *got) {
    put(name);
    put_value("hr", answer);
    put_value("null", got == NULL);
    put_value("untouched", got == (void *)0x11);
    if (answer == 0 && got != NULL && got != (void *)0x11) {
        put_value("count", count(got));
    }
    put("\r\n");
    return answer == 0 ? got : NULL;
}

static void *open1(const char *name, void *into, HANDLE shared, const IID *iid) {
    void *got = (void *)0x11;
    DWORD answer = SLOT(OPEN, into, DEVICE3_OPEN_SHARED_RESOURCE1)(into, shared, iid, &got);
    return got_of(name, answer, got);
}

static void *named(const char *name, void *into, const unsigned short *title, DWORD access, const IID *iid) {
    void *got = (void *)0x11;
    DWORD answer = SLOT(OPEN_NAMED, into, DEVICE3_OPEN_SHARED_RESOURCE_BY_NAME)(into, title, access, iid, &got);
    return got_of(name, answer, got);
}

static void describe(const char *name, void *resource) {
    DWORD desc[11];
    void *mutex = NULL;
    fill(desc, sizeof desc, 0xCC);
    SLOT(DESC, resource, 10)(resource, desc);
    put(name);
    put_words(desc, 11);
    put_value("mutex", SLOT(QUERY, resource, QUERY_INTERFACE)(resource, &IID_MUTEX, &mutex));
    put("\r\n");
    drop(mutex);
}

static void settle(void) {
    SLOT(CLEAR_STATE, first_context, CONTEXT2_CLEAR_STATE)(first_context);
    SLOT(CLEAR_STATE, second_context, CONTEXT2_CLEAR_STATE)(second_context);
    SLOT(FLUSH, first_context, CONTEXT2_FLUSH)(first_context);
    SLOT(FLUSH, second_context, CONTEXT2_FLUSH)(second_context);
}

static void closed(const char *name, HANDLE handle);

/* `source` を権利 `access`・指定 `options` で写した物を開く。 */
static void duplicated(const char *name, void *into, HANDLE source, DWORD access, DWORD options) {
    HANDLE made = NULL;
    int answer = DuplicateHandle(GetCurrentProcess(), source, GetCurrentProcess(), &made, access, 0, options);
    line(name, answer);
    drop(open1(name, into, made, &IID_TEXTURE));
    CloseHandle(made);
}

static void event_of(const char *name, const char *title, int open) {
    HANDLE made;
    SetLastError(0x77);
    made = open ? OpenEventA(0x1F0003, 0, title) : CreateEventA(NULL, 1, 0, title);
    put(name);
    put_value("null", made == NULL);
    put_value("error", GetLastError());
    put("\r\n");
    if (made != NULL) {
        CloseHandle(made);
    }
}

/* 名前の表を他の種類と分け合う決まりと、待ち合わせ。 */
static void names(void) {
    static const unsigned short TITLE[] = {'s', 'a', 'k', 'e', '_', 'o', 'w', 'n', 0};
    static const unsigned short RAISED[] = {'S', 'A', 'K', 'E', '_', 'C', 'A', 'S', 'E', 0};
    void *resource = texture("names", 0, 0x28, 0, NT | SHARED);
    void *sharing = sharing_of("names.query", resource);
    HANDLE made = make("names.make", sharing, NULL, READ_ACCESS | WRITE_ACCESS, TITLE);
    HANDLE signal = CreateEventA(NULL, 1, 0, "sake_case");
    DWORD answer;
    make("names.case", sharing, NULL, READ_ACCESS, RAISED);
    CloseHandle(signal);
    SetLastError(0x77);
    answer = WaitForSingleObject(made, 0);
    put("names.wait");
    put_value("answer", answer);
    put_value("error", GetLastError());
    put("\r\n");
    event_of("event.create", "sake_own", 0);
    event_of("event.create.case", "SAKE_OWN", 0);
    event_of("event.open", "sake_own", 1);
    event_of("event.open.case", "SAKE_OWN", 1);
    CloseHandle(made);
    event_of("event.after", "sake_own", 0);
    drop(sharing);
    drop(resource);
}

/* 権利と名前の細部。 */
static void rights(void *device1, void *first1) {
    void *resource = texture("rights", 0, 0x28, 0, NT | SHARED);
    void *sharing = sharing_of("rights.query", resource);
    void *opened, *again = NULL, *keyed, *keyed2, *mutex = NULL, *mutex2 = NULL;
    HANDLE none, other, reading, writing, both, made;
    static const DWORD asked[] = {READ_ACCESS, WRITE_ACCESS, READ_ACCESS | WRITE_ACCESS, 0x10, READ_ACCESS | 0x10, 0x10000000, 0xC0000000};
    static const DWORD given[] = {READ_ACCESS, WRITE_ACCESS, 0, 0x10000000, 0x40000000};
    DWORD i, j;
    none = make("rights.none", sharing, NULL, 0, NULL);
    other = make("rights.other", sharing, NULL, 0x10, NULL);
    drop(open1("open.none", device1, none, &IID_TEXTURE));
    drop(open1("open.other", device1, other, &IID_TEXTURE));
    drop(open1("open.none.own", first1, none, &IID_TEXTURE));
    for (i = 0; i < sizeof given / sizeof given[0]; i++) {
        made = make("given", sharing, NULL, given[i], RIGHTS);
        drop(open1("given.handle", device1, made, &IID_TEXTURE));
        for (j = 0; j < sizeof asked / sizeof asked[0]; j++) {
            drop(named("asked", device1, RIGHTS, asked[j], &IID_TEXTURE));
        }
        closed("given.close", made);
    }
    reading = make("source.read", sharing, NULL, READ_ACCESS, NULL);
    writing = make("source.write", sharing, NULL, WRITE_ACCESS, NULL);
    both = make("source.both", sharing, NULL, READ_ACCESS | WRITE_ACCESS, NULL);
    duplicated("dup.same.write", device1, writing, 0, 2);
    duplicated("dup.zero", device1, both, 0, 0);
    duplicated("dup.read", device1, both, READ_ACCESS, 0);
    duplicated("dup.write", device1, both, WRITE_ACCESS, 0);
    duplicated("dup.widen", device1, writing, READ_ACCESS, 0);
    closed("source.read.close", reading);
    closed("source.write.close", writing);
    made = make("global", sharing, NULL, READ_ACCESS | WRITE_ACCESS, GLOBAL);
    drop(named("global.open", device1, GLOBAL, READ_ACCESS, &IID_TEXTURE));
    drop(named("global.bare", device1, GLOBAL + 7, READ_ACCESS, &IID_TEXTURE));
    CloseHandle(made);
    made = make("reused", sharing, NULL, READ_ACCESS, NAME);
    CloseHandle(made);
    opened = open1("from", device1, both, &IID_TEXTURE);
    if (opened != NULL) {
        void *sharing2 = sharing_of("from.query", opened);
        HANDLE legacy = (HANDLE)0x11;
        DWORD answer;
        made = make("from.make", sharing2, NULL, READ_ACCESS | WRITE_ACCESS, NULL);
        drop(open1("from.open", first1, made, &IID_TEXTURE));
        answer = SLOT(HANDLE_OF, sharing2, RESOURCE_SHARED_HANDLE)(sharing2, &legacy);
        put("from.get");
        put_value("hr", answer);
        put_value("untouched", legacy == (HANDLE)0x11);
        put("\r\n");
        CloseHandle(made);
        drop(sharing2);
        drop(opened);
    }
    keyed = texture("mutex", 0, 0x28, 0, NT | KEYED);
    sharing_of("mutex.sharing", keyed);
    {
        void *sharing2 = sharing_of("mutex.query", keyed);
        made = make("mutex.make", sharing2, NULL, READ_ACCESS | WRITE_ACCESS, NULL);
        keyed2 = open1("mutex.open", device1, made, &IID_TEXTURE);
        drop(sharing2);
    }
    line("mutex.first", SLOT(QUERY, keyed, QUERY_INTERFACE)(keyed, &IID_MUTEX, &mutex));
    line("mutex.second", SLOT(QUERY, keyed2, QUERY_INTERFACE)(keyed2, &IID_MUTEX, &mutex2));
    line("acquire", SLOT(ACQUIRE, mutex, 8)(mutex, 0, 0));
    line("acquire.other", SLOT(ACQUIRE, mutex2, 8)(mutex2, 0, 0));
    line("release", SLOT(RELEASE_SYNC, mutex, 9)(mutex, 5));
    line("acquire.key", SLOT(ACQUIRE, mutex2, 8)(mutex2, 5, 0));
    line("release.other", SLOT(RELEASE_SYNC, mutex2, 9)(mutex2, 0));
    CloseHandle(made);
    CloseHandle(none);
    CloseHandle(other);
    CloseHandle(both);
}

static void closed(const char *name, HANDLE handle) {
    int answer;
    SetLastError(0x77);
    answer = CloseHandle(handle);
    put(name);
    put_value("answer", answer);
    put_value("error", GetLastError());
    put("\r\n");
}

/* 共有の旗ごとに、作る答えだけを出す。 */
static void shapes(void) {
    static const DWORD flags[] = {NT, NT | SHARED, NT | KEYED, NT | KEYED | SHARED, KEYED};
    static const DWORD planes[][11] = {
        {SIDE, SIDE, 2, 1, BGRA, 1, 0, 0, 0x8, 0, NT | SHARED},
        {SIDE, SIDE, 1, 2, BGRA, 1, 0, 0, 0x8, 0, NT | SHARED},
        {SIDE, SIDE, 1, 6, BGRA, 1, 0, 0, 0x8, 0, NT | SHARED | 4},
        {SIDE, SIDE, 1, 1, BGRA, 4, 0, 0, 0x20, 0, NT | SHARED},
        {SIDE, SIDE, 1, 1, 45, 1, 0, 0, 0x40, 0, NT | SHARED},
        {SIDE, SIDE, 1, 1, BGRA, 1, 0, 3, 0, 0x20000, NT | SHARED},
        {SIDE, SIDE, 1, 1, BGRA, 1, 0, 2, 0x8, 0x10000, NT | SHARED},
        {SIDE, SIDE, 1, 1, BGRA, 1, 0, 0, 0, 0, NT | SHARED},
        {SIDE, SIDE, 1, 1, 71, 1, 0, 0, 0x8, 0, NT | SHARED},
    };
    static const DWORD lines[] = {SIDE, 1, 1, BGRA, 0, 0x8, 0, NT | SHARED};
    static const DWORD volumes[] = {SIDE, SIDE, SIDE, 1, BGRA, 0, 0x8, 0, NT | SHARED};
    static const DWORD buffers[] = {64, 0, 8, 0, NT | SHARED, 0};
    DWORD i;
    void *made;
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        made = texture("flags", 0, 0x28, 0, flags[i]);
        drop(made);
    }
    for (i = 0; i < sizeof planes / sizeof planes[0]; i++) {
        made = NULL;
        line("plane", SLOT(MAKE_DATA, first, DEVICE3_CREATE_TEXTURE_2D)(first, planes[i], NULL, &made));
        drop(made);
    }
    made = NULL;
    line("line", SLOT(MAKE_DATA, first, DEVICE3_CREATE_TEXTURE_1D)(first, lines, NULL, &made));
    drop(made);
    made = NULL;
    line("volume", SLOT(MAKE_DATA, first, DEVICE3_CREATE_TEXTURE_3D)(first, volumes, NULL, &made));
    drop(made);
    made = NULL;
    line("buffer", SLOT(MAKE_DATA, first, DEVICE3_CREATE_BUFFER)(first, buffers, NULL, &made));
    drop(made);
}

void entry(void) {
    void *shared, *other, *legacy, *plain, *keyed, *opened, *got, *sharing, *sharing2, *sharing3, *device1 = NULL, *first1 = NULL;
    HANDLE handle, again, title, reading, writing, both, event, duplicate = NULL, legacy_handle = NULL, keyed_handle, gone;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11nthandle: start\r\n");
    make_device("first", &first, &first_context);
    make_device("second", &second, &second_context);
    line("second.device1", SLOT(QUERY, second, QUERY_INTERFACE)(second, &IID_DEVICE1, &device1));
    line("first.device1", SLOT(QUERY, first, QUERY_INTERFACE)(first, &IID_DEVICE1, &first1));
    shapes();
    shared = texture("shared", 0, 0x28, 0, NT | SHARED);
    other = texture("other", 0, 0x28, 0, NT | SHARED);
    keyed = texture("keyed", 0, 0x28, 0, NT | KEYED);
    legacy = texture("legacy", 0, 0x28, 0, SHARED);
    plain = texture("plain", 0, 0x28, 0, 0);
    sharing = sharing_of("shared.query", shared);
    sharing2 = sharing_of("other.query", other);
    sharing3 = sharing_of("plain.query", plain);
    make("plain.make", sharing3, NULL, READ_ACCESS | WRITE_ACCESS, NULL);
    drop(sharing3);
    sharing3 = sharing_of("legacy.query", legacy);
    make("legacy.make", sharing3, NULL, READ_ACCESS | WRITE_ACCESS, NULL);
    line("legacy.get", SLOT(HANDLE_OF, sharing3, RESOURCE_SHARED_HANDLE)(sharing3, &legacy_handle));
    drop(sharing3);
    {
        HANDLE none = (HANDLE)0x11;
        DWORD answer = SLOT(HANDLE_OF, sharing, RESOURCE_SHARED_HANDLE)(sharing, &none);
        put("shared.get");
        put_value("hr", answer);
        put_value("null", none == NULL);
        put_value("untouched", none == (HANDLE)0x11);
        put("\r\n");
    }
    line("no.out", SLOT(MAKE_SHARED, sharing, RESOURCE_CREATE_SHARED)(sharing, NULL, READ_ACCESS, NULL, NULL));
    make("access.none", sharing, NULL, 0, NULL);
    make("access.other", sharing, NULL, 0x10, NULL);
    reading = make("read", sharing, NULL, READ_ACCESS, NULL);
    writing = make("write", sharing, NULL, WRITE_ACCESS, NULL);
    both = make("both", sharing, NULL, READ_ACCESS | WRITE_ACCESS, NULL);
    again = make("both.again", sharing, NULL, READ_ACCESS | WRITE_ACCESS, NULL);
    put("distinct");
    put_value("value", reading != writing && both != again);
    put("\r\n");
    handle = both;
    make("name.empty", sharing2, NULL, READ_ACCESS | WRITE_ACCESS, EMPTY);
    make("name.slashed", sharing2, NULL, READ_ACCESS | WRITE_ACCESS, SLASHED);
    title = make("named", sharing, NULL, READ_ACCESS | WRITE_ACCESS, NAME);
    make("named.again", sharing, NULL, READ_ACCESS | WRITE_ACCESS, NAME);
    make("named.upper", sharing, NULL, READ_ACCESS | WRITE_ACCESS, UPPER);
    make("named.other.resource", sharing2, NULL, READ_ACCESS | WRITE_ACCESS, NAME);
    make("named.local", sharing2, NULL, READ_ACCESS | WRITE_ACCESS, LOCAL);
    {
        HANDLE signal = CreateEventA(NULL, 1, 1, "sake_nt_event");
        static const unsigned short SIGNAL[] = {'s', 'a', 'k', 'e', '_', 'n', 't', '_', 'e', 'v', 'e', 'n', 't', 0};
        make("named.event", sharing2, NULL, READ_ACCESS | WRITE_ACCESS, SIGNAL);
        named("open.event.name", device1, SIGNAL, READ_ACCESS | WRITE_ACCESS, &IID_TEXTURE);
        event = signal;
    }
    {
        DWORD flags = 0x55;
        put("handle");
        put_value("wait", WaitForSingleObject(handle, 0));
        put_value("information", GetHandleInformation(handle, &flags));
        put_value("flags", flags);
        put("\r\n");
    }
    {
        DWORD security[3] = {12, 0, 1};
        HANDLE inherited = make("inherit", sharing, security, READ_ACCESS, NULL);
        DWORD flags = 0x55;
        put("inherit.information");
        put_value("answer", GetHandleInformation(inherited, &flags));
        put_value("flags", flags);
        put("\r\n");
        CloseHandle(inherited);
    }
    write(first_context, shared, 0x1000);
    got = (void *)0x11;
    got_of("old.open", SLOT(OPEN, second, DEVICE3_OPEN_SHARED_RESOURCE)(second, handle, &IID_TEXTURE, &got), got);
    opened = open1("open", device1, handle, &IID_TEXTURE);
    if (opened != NULL) {
        describe("opened", opened);
        look("second.reads", second, second_context, opened);
        write(second_context, opened, 0x2000);
        look("first.reads", first, first_context, shared);
    }
    got = open1("twice", device1, handle, &IID_TEXTURE);
    put("twice");
    put_value("same", got == opened);
    put("\r\n");
    drop(got);
    got = open1("own", first1, handle, &IID_TEXTURE);
    put("own");
    put_value("same", got == shared);
    put("\r\n");
    drop(got);
    drop(open1("resource.iid", device1, handle, &IID_RESOURCE));
    drop(open1("sharing.iid", device1, handle, &IID_SHARING1));
    drop(open1("nothing.iid", device1, handle, &IID_NOTHING));
    drop(open1("read.open", device1, reading, &IID_TEXTURE));
    drop(open1("write.open", device1, writing, &IID_TEXTURE));
    open1("null.handle", device1, NULL, &IID_TEXTURE);
    open1("bogus.handle", device1, (HANDLE)0x1234, &IID_TEXTURE);
    open1("event.handle", device1, event, &IID_TEXTURE);
    open1("legacy.handle", device1, legacy_handle, &IID_TEXTURE);
    line("null.out", SLOT(OPEN, device1, DEVICE3_OPEN_SHARED_RESOURCE1)(device1, handle, &IID_TEXTURE, NULL));
    drop(named("by.name", device1, NAME, READ_ACCESS | WRITE_ACCESS, &IID_TEXTURE));
    drop(named("by.name.read", device1, NAME, READ_ACCESS, &IID_TEXTURE));
    drop(named("by.name.write", device1, NAME, WRITE_ACCESS, &IID_TEXTURE));
    drop(named("by.name.none", device1, NAME, 0, &IID_TEXTURE));
    named("by.name.upper", device1, UPPER, READ_ACCESS | WRITE_ACCESS, &IID_TEXTURE);
    named("by.name.local", device1, LOCAL, READ_ACCESS | WRITE_ACCESS, &IID_TEXTURE);
    named("by.name.other", device1, OTHER, READ_ACCESS | WRITE_ACCESS, &IID_TEXTURE);
    named("by.name.empty", device1, EMPTY, READ_ACCESS | WRITE_ACCESS, &IID_TEXTURE);
    named("by.name.null", device1, NULL, READ_ACCESS | WRITE_ACCESS, &IID_TEXTURE);
    named("by.name.iid", device1, NAME, READ_ACCESS | WRITE_ACCESS, &IID_NOTHING);
    line("by.name.out", SLOT(OPEN_NAMED, device1, DEVICE3_OPEN_SHARED_RESOURCE_BY_NAME)(device1, NAME, READ_ACCESS, &IID_TEXTURE, NULL));
    {
        int answer = DuplicateHandle(GetCurrentProcess(), title, GetCurrentProcess(), &duplicate, 0, 0, 2);
        line("duplicate", answer);
    }
    closed("close.title", title);
    drop(named("after.close.name", device1, NAME, READ_ACCESS, &IID_TEXTURE));
    open1("after.close.handle", device1, title, &IID_TEXTURE);
    drop(open1("duplicate.open", device1, duplicate, &IID_TEXTURE));
    closed("close.duplicate", duplicate);
    named("after.all.name", device1, NAME, READ_ACCESS, &IID_TEXTURE);
    keyed_handle = NULL;
    sharing3 = sharing_of("keyed.query", keyed);
    keyed_handle = make("keyed.make", sharing3, NULL, READ_ACCESS | WRITE_ACCESS, NULL);
    drop(sharing3);
    got = open1("keyed.open", device1, keyed_handle, &IID_TEXTURE);
    if (got != NULL) {
        describe("keyed.opened", got);
        drop(got);
    }
    gone = make("gone.make", sharing2, NULL, READ_ACCESS | WRITE_ACCESS, OTHER);
    drop(sharing2);
    line("release.other", SLOT(COUNT, other, RELEASE)(other));
    settle();
    got = open1("kept.by.handle", device1, gone, &IID_TEXTURE);
    drop(got);
    got = named("kept.by.name", device1, OTHER, READ_ACCESS, &IID_TEXTURE);
    drop(got);
    closed("close.gone", gone);
    settle();
    named("gone.name", device1, OTHER, READ_ACCESS, &IID_TEXTURE);
    drop(opened);
    drop(sharing);
    line("release.shared", SLOT(COUNT, shared, RELEASE)(shared));
    settle();
    drop(open1("last.handle", device1, handle, &IID_TEXTURE));
    rights(device1, first1);
    names();
    put("d3d11nthandle: end\r\n");
    ExitProcess(42);
}
