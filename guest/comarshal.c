/*
 * ole32 の CoMarshalInterface・CoUnmarshalInterface・CoReleaseMarshalData と、スレッドの間で渡す二つの関数。
 *
 * 別のアパートメントへは MTA のスレッドだけを測る (STA の代理は呼ぶ側がメッセージを回さないと終わらない)。
 * 行は `名前 =HRESULT r数` (数は自分のオブジェクトの参照の数) で、流れを使う行は `@位置`、取り出した番地があれば
 * `same`・`other`・`null` を足す。
 */
#include "row.h"

typedef long HRESULT;
typedef struct { DWORD low, high; } Large;
typedef struct Stream Stream;
typedef struct {
    HRESULT(WINAPI *query)(Stream *, const DWORD *, void **);
    DWORD(WINAPI *add_ref)(Stream *);
    DWORD(WINAPI *release)(Stream *);
    HRESULT(WINAPI *read)(Stream *, void *, DWORD, DWORD *);
    HRESULT(WINAPI *write)(Stream *, const void *, DWORD, DWORD *);
    HRESULT(WINAPI *seek)(Stream *, DWORD, DWORD, DWORD, Large *);
} StreamTable;
struct Stream {
    const StreamTable *table;
};

IMPORT HRESULT WINAPI CoInitializeEx(void *reserved, DWORD model);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CreateStreamOnHGlobal(HANDLE memory, int delete_on_release, Stream **stream);
IMPORT HRESULT WINAPI CoMarshalInterface(Stream *stream, const DWORD *iid, void *object, DWORD context, void *reserved, DWORD flags);
IMPORT HRESULT WINAPI CoUnmarshalInterface(Stream *stream, const DWORD *iid, void **object);
IMPORT HRESULT WINAPI CoReleaseMarshalData(Stream *stream);
IMPORT HRESULT WINAPI CoMarshalInterThreadInterfaceInStream(const DWORD *iid, void *object, Stream **stream);
IMPORT HRESULT WINAPI CoGetInterfaceAndReleaseStream(Stream *stream, const DWORD *iid, void **object);
IMPORT HANDLE WINAPI CreateThread(void *security, DWORD stack, DWORD(WINAPI *start)(void *), void *parameter, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);

static const DWORD IID_UNKNOWN_[4] = {0, 0, 0xC0, 0x46000000};
static const DWORD IID_CUSTOM[4] = {0x5A4B0101, 0x11D00001, 0x0000A0B1, 0x00000001};
static const DWORD IID_OTHER[4] = {0x11111111, 2, 3, 4};

typedef struct {
    const void *const *table;
    DWORD count;
} Object;

static DWORD WINAPI keep(Object *self) { return ++self->count; }
static DWORD WINAPI drop(Object *self) { return --self->count; }

static int same_iid(const DWORD *a, const DWORD *b) {
    return a[0] == b[0] && a[1] == b[1] && a[2] == b[2] && a[3] == b[3];
}

static HRESULT WINAPI query(Object *self, const DWORD *iid, void **object) {
    if (same_iid(iid, IID_UNKNOWN_) || same_iid(iid, IID_CUSTOM)) {
        *object = self;
        self->count++;
        return 0;
    }
    *object = 0;
    return (HRESULT)0x80004002;
}

static const DWORD *asked;

/* IUnknown と、今試す IID だけに答える (IMarshal などには答えない)。 */
static HRESULT WINAPI query_all(Object *self, const DWORD *iid, void **object) {
    if (same_iid(iid, IID_UNKNOWN_) || same_iid(iid, asked)) {
        *object = self;
        self->count++;
        return 0;
    }
    *object = 0;
    return (HRESULT)0x80004002;
}

static const void *const TABLE[] = {query, keep, drop};
static const void *const ALL[] = {query_all, keep, drop};
static Object object = {TABLE, 1};

static void start(const char *name, HRESULT result) {
    add_text(name);
    add_text(" =");
    add_number((DWORD)result);
    add_text(" r");
    add_number(object.count);
}

static void position(Stream *stream) {
    Large at = {0, 0};
    stream->table->seek(stream, 0, 0, 1, &at);
    add_text(" @");
    add_number(at.low);
}

static void rewind_stream(Stream *stream) {
    stream->table->seek(stream, 0, 0, 0, 0);
}

static Stream *fresh(void) {
    Stream *stream = 0;
    CreateStreamOnHGlobal(0, 1, &stream);
    return stream;
}

static void identity(void *got) {
    add_text(got == 0 ? " null" : got == (void *)&object ? " same" : " other");
}

static void marshal(const char *name, Stream *stream, const DWORD *iid, void *thing, DWORD flags) {
    HRESULT result = CoMarshalInterface(stream, iid, thing, 3, 0, flags);
    start(name, result);
    if (stream != 0) {
        position(stream);
    }
    finish();
}

static void *unmarshal(const char *name, Stream *stream, const DWORD *iid) {
    void *got = (void *)&object.count;
    rewind_stream(stream);
    HRESULT result = CoUnmarshalInterface(stream, iid, &got);
    start(name, result);
    position(stream);
    identity(got);
    finish();
    return got;
}

static void release_data(const char *name, Stream *stream) {
    rewind_stream(stream);
    HRESULT result = CoReleaseMarshalData(stream);
    start(name, result);
    position(stream);
    finish();
}

static void let_go(void *got) {
    if (got == (void *)&object) {
        drop(&object);
    }
}

static void header(Stream *stream) {
    DWORD words[2] = {0, 0};
    DWORD got = 0;
    rewind_stream(stream);
    stream->table->read(stream, words, 8, &got);
    add_text("header ");
    add_hex(words[0], 8);
    add(' ');
    add_number(words[1]);
    finish();
}

static void dump(const char *name, Stream *stream) {
    unsigned char bytes[68];
    DWORD got = 0;
    rewind_stream(stream);
    stream->table->read(stream, bytes, sizeof(bytes), &got);
    add_text(name);
    add(' ');
    add_number(got);
    add(' ');
    for (DWORD i = 24; i < got && i < 32; i++) {
        add_hex(bytes[i], 2);
    }
    finish();
}

static const DWORD IIDS[][4] = {
    {1, 0, 0xC0, 0x46000000},          {0xB, 0, 0xC0, 0x46000000},        {0xC, 0, 0xC0, 0x46000000},          {0xD, 0, 0xC0, 0x46000000},
    {0x20400, 0, 0xC0, 0x46000000},    {0x20404, 0, 0xC0, 0x46000000},    {0x100, 0, 0xC0, 0x46000000},        {0x101, 0, 0xC0, 0x46000000},
    {0x109, 0, 0xC0, 0x46000000},      {0x10B, 0, 0xC0, 0x46000000},      {0x10C, 0, 0xC0, 0x46000000},        {0x10E, 0, 0xC0, 0x46000000},
    {0x112, 0, 0xC0, 0x46000000},      {0x118, 0, 0xC0, 0x46000000},      {0x121, 0, 0xC0, 0x46000000},        {0x122, 0, 0xC0, 0x46000000},
    {0x0F, 0, 0xC0, 0x46000000},       {0x10F, 0, 0xC0, 0x46000000},      {0xC733A30, 0x11CE2A1C, 0xAA00E5AD, 0x3D774400}, {0x0C733A30, 0x11CE2A1C, 0xAA00E5AD, 0x3D774400},
};

static void rounds(const char *names[6], DWORD flags) {
    Stream *stream = fresh();
    marshal(names[0], stream, IID_UNKNOWN_, &object, flags);
    void *first = unmarshal(names[1], stream, IID_UNKNOWN_);
    let_go(first);
    start("let_go", 0);
    finish();
    void *second = unmarshal(names[2], stream, IID_UNKNOWN_);
    let_go(second);
    release_data(names[3], stream);
    void *third = unmarshal(names[4], stream, IID_UNKNOWN_);
    let_go(third);
    release_data(names[5], stream);
}

static Stream *handed;

static DWORD WINAPI worker(void *model) {
    CoInitializeEx(0, (DWORD)(unsigned long)model);
    void *got = 0;
    HRESULT result = CoGetInterfaceAndReleaseStream(handed, IID_UNKNOWN_, &got);
    start("worker.get", result);
    identity(got);
    finish();
    let_go(got);
    CoUninitialize();
    return 0;
}

static void threads(const char *name, DWORD model) {
    handed = 0;
    HRESULT result = CoMarshalInterThreadInterfaceInStream(IID_UNKNOWN_, &object, &handed);
    start(name, result);
    finish();
    HANDLE thread = CreateThread(0, 0, worker, (void *)(unsigned long)model, 0, 0);
    start("join", (HRESULT)WaitForSingleObject(thread, 5000));
    finish();
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    Stream *stream = fresh();
    marshal("noinit.marshal", stream, IID_UNKNOWN_, &object, 0);
    release_data("noinit.release", stream);
    CoInitializeEx(0, 2);

    marshal("normal", stream, IID_UNKNOWN_, &object, 0);
    header(stream);
    rewind_stream(stream);

    const char *normal[6] = {"n.marshal", "n.first", "n.second", "n.release", "n.third", "n.release2"};
    rounds(normal, 0);
    const char *strong[6] = {"s.marshal", "s.first", "s.second", "s.release", "s.third", "s.release2"};
    rounds(strong, 1);
    const char *weak[6] = {"w.marshal", "w.first", "w.second", "w.release", "w.third", "w.release2"};
    rounds(weak, 2);

    Stream *a = fresh();
    marshal("release_only.marshal", a, IID_UNKNOWN_, &object, 0);
    release_data("release_only.release", a);
    let_go(unmarshal("release_only.unmarshal", a, IID_UNKNOWN_));

    Stream *b = fresh();
    marshal("custom", b, IID_CUSTOM, &object, 0);
    marshal("other", b, IID_OTHER, &object, 0);
    marshal("null_stream", 0, IID_UNKNOWN_, &object, 0);
    marshal("null_object", b, IID_UNKNOWN_, 0, 0);
    marshal("bad_flags", b, IID_UNKNOWN_, &object, 0x100);
    start("bad_context", CoMarshalInterface(b, IID_UNKNOWN_, &object, 100, 0, 0));
    finish();
    start("empty.release", CoReleaseMarshalData(fresh()));
    finish();
    let_go(unmarshal("empty.unmarshal", fresh(), IID_UNKNOWN_));
    Stream *junk = fresh();
    DWORD words[8] = {1, 2, 3, 4, 5, 6, 7, 8}, wrote = 0;
    junk->table->write(junk, words, sizeof(words), &wrote);
    let_go(unmarshal("junk.unmarshal", junk, IID_UNKNOWN_));
    release_data("junk.release", junk);
    start("null_out", CoUnmarshalInterface(junk, IID_UNKNOWN_, 0));
    finish();
    start("null_in", CoUnmarshalInterface(0, IID_UNKNOWN_, &(void *){0}));
    finish();
    start("null_release", CoReleaseMarshalData(0));
    finish();

    Stream *c = fresh();
    marshal("cross.marshal", c, IID_UNKNOWN_, &object, 0);
    let_go(unmarshal("cross.custom", c, IID_CUSTOM));
    Stream *d = fresh();
    marshal("cross2.marshal", d, IID_UNKNOWN_, &object, 0);
    let_go(unmarshal("cross2.other", d, IID_OTHER));
    release_data("cross2.release", d);

    for (int i = 0; i < 18; i++) {
        Stream *each = fresh();
        add_text("iid.");
        add_hex(IIDS[i][0], 5);
        object.table = ALL;
        asked = IIDS[i];
        HRESULT result = CoMarshalInterface(each, IIDS[i], &object, 3, 0, 0);
        start("", result);
        position(each);
        finish();
        CoReleaseMarshalData((rewind_stream(each), each));
        object.table = TABLE;
    }

    for (DWORD flags = 0; flags < 6; flags++) {
        Stream *each = fresh();
        add_text("flags.");
        add_number(flags);
        HRESULT result = CoMarshalInterface(each, IID_UNKNOWN_, &object, 3, 0, flags);
        start("", result);
        position(each);
        finish();
        rewind_stream(each);
        CoReleaseMarshalData(each);
    }
    /* 2 と 4 は機械に依る長さになるので測らない。 */
    static const DWORD CONTEXTS[4] = {0, 1, 3, 5};
    for (int at = 0; at < 4; at++) {
        DWORD context = CONTEXTS[at];
        Stream *each = fresh();
        add_text("context.");
        add_number(context);
        HRESULT result = CoMarshalInterface(each, IID_UNKNOWN_, &object, context, 0, 0);
        start("", result);
        position(each);
        finish();
        if (result == 0) {
            dump("context.data", each);
            rewind_stream(each);
            CoReleaseMarshalData(each);
        }
    }

    for (DWORD flags = 0; flags < 3; flags++) {
        Stream *each = fresh();
        CoMarshalInterface(each, IID_UNKNOWN_, &object, 3, 0, flags);
        dump("std", each);
        rewind_stream(each);
        CoReleaseMarshalData(each);
    }

    object.table = ALL;
    asked = IIDS[4];
    const char *disp[6] = {"d.marshal", "d.first", "d.second", "d.release", "d.third", "d.release2"};
    for (DWORD flags = 0; flags < 2; flags++) {
        Stream *each = fresh();
        marshal(disp[0], each, IIDS[4], &object, flags);
        let_go(unmarshal(disp[1], each, IIDS[4]));
        start("let_go", 0);
        finish();
        let_go(unmarshal(disp[2], each, IIDS[4]));
        release_data(disp[3], each);
        let_go(unmarshal(disp[4], each, IIDS[4]));
        release_data(disp[5], each);
    }
    Stream *p1 = fresh(), *p2 = fresh(), *p3 = fresh();
    marshal("p.unknown", p1, IID_UNKNOWN_, &object, 0);
    marshal("p.dispatch", p2, IIDS[4], &object, 0);
    marshal("p.stream", p3, IIDS[2], &object, 0);
    release_data("p.release_unknown", p1);
    release_data("p.release_dispatch", p2);
    release_data("p.release_stream", p3);
    Stream *q1 = fresh(), *q2 = fresh();
    marshal("q.dispatch", q1, IIDS[4], &object, 0);
    marshal("q.dispatch2", q2, IIDS[4], &object, 0);
    let_go(unmarshal("q.first", q1, IID_UNKNOWN_));
    let_go(unmarshal("q.second", q2, IID_CUSTOM));
    object.table = TABLE;

    Stream *x = fresh(), *y = fresh();
    marshal("mix.normal", x, IID_UNKNOWN_, &object, 0);
    marshal("mix.strong", y, IID_UNKNOWN_, &object, 1);
    let_go(unmarshal("mix.n1", x, IID_UNKNOWN_));
    let_go(unmarshal("mix.n2", x, IID_UNKNOWN_));
    let_go(unmarshal("mix.s1", y, IID_UNKNOWN_));
    release_data("mix.release_n", x);
    release_data("mix.release_s", y);
    let_go(unmarshal("mix.s2", y, IID_UNKNOWN_));
    start("mix.end", 0);
    finish();

    Stream *u = fresh(), *v = fresh();
    marshal("two.a", u, IID_UNKNOWN_, &object, 0);
    marshal("two.b", v, IID_UNKNOWN_, &object, 0);
    release_data("two.release_a", u);
    release_data("two.release_a2", u);
    release_data("two.release_a3", u);
    let_go(unmarshal("two.b.unmarshal", v, IID_UNKNOWN_));

    Stream *cut = fresh();
    DWORD meow[3] = {0x574f454d, 1, 0}, sent = 0;
    cut->table->write(cut, meow, sizeof(meow), &sent);
    let_go(unmarshal("cut.unmarshal", cut, IID_UNKNOWN_));
    Stream *kind = fresh();
    DWORD odd[24] = {0x574f454d, 9};
    kind->table->write(kind, odd, sizeof(odd), &sent);
    let_go(unmarshal("kind.unmarshal", kind, IID_UNKNOWN_));

    Stream *left = fresh();
    marshal("left.marshal", left, IID_UNKNOWN_, &object, 1);
    CoUninitialize();
    start("after_uninit", 0);
    finish();

    CoInitializeEx(0, 0);
    Stream *m = fresh();
    marshal("mta.marshal", m, IID_UNKNOWN_, &object, 0);
    let_go(unmarshal("mta.unmarshal", m, IID_UNKNOWN_));
    Stream *custom = fresh();
    marshal("mta.custom", custom, IID_CUSTOM, &object, 0);
    let_go(unmarshal("mta.custom.unmarshal", custom, IID_CUSTOM));
    threads("mta.hand", 0);
    CoUninitialize();
    start("end", 0);
    finish();
    ExitProcess(42);
}
