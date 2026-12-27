/*
 * advapi32 の性能カウンター (perflib V2) の提供側と利用側の縦断シナリオ (PerfStartProvider(Ex)・PerfStopProvider・
 * PerfSetCounterSetInfo・PerfCreateInstance・PerfDeleteInstance・PerfSetCounterRefValue・PerfSetULongCounterValue・
 * PerfSetULongLongCounterValue・PerfOpenQueryHandle・PerfCloseQueryHandle・PerfAddCounters・PerfQueryCounterData)。
 *
 * ハンドルと番地は書かず、0 かどうかと、返った塊の中の位置と値だけを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned long long ULONGLONG;
typedef struct {
    DWORD data[4];
} GUID_BYTES;

typedef struct {
    DWORD size, reserved;
    void *callback, *allocate, *release, *memory;
} PROVIDER_CONTEXT;

typedef struct {
    DWORD id, type;
    ULONGLONG attrib;
    DWORD size, detail;
    long scale;
    DWORD offset;
} COUNTER_INFO;

typedef struct {
    GUID_BYTES set, provider;
    DWORD count, instance_type;
    COUNTER_INFO counters[4];
} SET_TEMPLATE;

typedef struct {
    GUID_BYTES set;
    DWORD size, id, name_offset, name_size;
} INSTANCE;

typedef struct {
    GUID_BYTES set;
    DWORD status, size, counter, instance, index, reserved;
} IDENTIFIER;

typedef struct {
    DWORD total, counters;
    ULONGLONG stamp, stamp100, frequency;
    unsigned short time[8];
} DATA_HEADER;

IMPORT DWORD WINAPI PerfStartProvider(const GUID_BYTES *provider, void *callback, HANDLE *out);
IMPORT DWORD WINAPI PerfStartProviderEx(const GUID_BYTES *provider, PROVIDER_CONTEXT *context, HANDLE *out);
IMPORT DWORD WINAPI PerfStopProvider(HANDLE provider);
IMPORT DWORD WINAPI PerfSetCounterSetInfo(HANDLE provider, SET_TEMPLATE *set, DWORD size);
IMPORT INSTANCE *WINAPI PerfCreateInstance(HANDLE provider, const GUID_BYTES *set, const WCHAR *name, DWORD id);
IMPORT DWORD WINAPI PerfDeleteInstance(HANDLE provider, INSTANCE *instance);
IMPORT DWORD WINAPI PerfSetCounterRefValue(HANDLE provider, INSTANCE *instance, DWORD counter, void *address);
IMPORT DWORD WINAPI PerfSetULongCounterValue(HANDLE provider, INSTANCE *instance, DWORD counter, DWORD value);
IMPORT DWORD WINAPI PerfSetULongLongCounterValue(HANDLE provider, INSTANCE *instance, DWORD counter, ULONGLONG value);
IMPORT DWORD WINAPI PerfOpenQueryHandle(const WCHAR *machine, HANDLE *out);
IMPORT DWORD WINAPI PerfCloseQueryHandle(HANDLE query);
IMPORT DWORD WINAPI PerfAddCounters(HANDLE query, IDENTIFIER *counters, DWORD size);
IMPORT DWORD WINAPI PerfQueryCounterData(HANDLE query, DATA_HEADER *data, DWORD size, DWORD *needed);

IMPORT void WINAPI GetSystemTime(unsigned short *time);

static const GUID_BYTES provider_id = {{0x8a1b2c3du, 0x4f5e6071u, 0x82938a4bu, 0x5c6d7e8fu}};
static const GUID_BYTES set_id = {{0x1f2e3d4cu, 0x5b6a7988u, 0x97a6b5c4u, 0xd3e2f100u}};
static const GUID_BYTES other_id = {{0x0badf00du, 0x11112222u, 0x33334444u, 0x55556666u}};

static const GUID_BYTES mixed_id = {{0x7e57ab1eu, 0x01020304u, 0x05060708u, 0x090a0b0cu}};
static const GUID_BYTES twice_id = {{0x2b2b2b2bu, 0x3c3c3c3cu, 0x4d4d4d4du, 0x5e5e5e5eu}};
static SET_TEMPLATE set;

static void put_text(const char *name, DWORD value) {
    line(name, value);
}

static void begin(const char *name) {
    put(name);
    put("\r\n");
    SetLastError(0x1234);
}

static void result(DWORD value) {
    put_text(" result", value);
}

static void fill_set(const GUID_BYTES *id, DWORD count) {
    DWORD i;
    set.set = *id;
    set.provider = provider_id;
    set.count = count;
    set.instance_type = 2;
    for (i = 0; i < 4; i++) {
        set.counters[i].id = i + 1;
        set.counters[i].type = i == 1 ? 0x00010100u : 0x00010000u;
        set.counters[i].attrib = i == 2 ? 1 : 0;
        set.counters[i].size = i == 1 ? 8 : 4;
        set.counters[i].detail = 100;
        set.counters[i].scale = 0;
        set.counters[i].offset = 0;
    }
}

static void dword_at(const char *name, const INSTANCE *instance, DWORD offset) {
    put_text(name, *(const DWORD *)((const unsigned char *)instance + offset));
}

/* 塊の見出しの後ろ。番地を持つ欄 (参照のカウンター) は、指す先が `target` かどうかを書く。 */
static void dump(const INSTANCE *instance, const void *target) {
    DWORD i;
    put_text(" set matches", instance->set.data[0] == set_id.data[0] && instance->set.data[3] == set_id.data[3]);
    put_text(" size", instance->size);
    put_text(" id", instance->id);
    put_text(" name offset", instance->name_offset);
    put_text(" name size", instance->name_size);
    for (i = 32; i + 4 <= instance->name_offset && i < 96; i += 4) {
        const DWORD value = *(const DWORD *)((const unsigned char *)instance + i);
        put(" at ");
        put_hex(i);
        if (value == (DWORD)(SIZE_T)target && value != 0) {
            put("=target\r\n");
            /* 番地の上の半分は機械で変わる。 */
            i += sizeof(void *) - 4;
        } else {
            put("=");
            put_hex(value);
            put("\r\n");
        }
    }
    for (i = 0; i < instance->name_size && i < 64; i += 4) {
        dword_at(" name", instance, instance->name_offset + i);
    }
}

/* 型の大きさの指定と Size の欄が食い違うカウンターと、別の提供側や型の同じ組の登録。 */
static void mixed_sets(HANDLE provider, HANDLE extended) {
    static const WCHAR name[] = {'m', 'i', 'x', 0};
    static const DWORD types[4] = {0x00000000u, 0x00000100u, 0x00000200u, 0x00000300u};
    static const DWORD sizes[4] = {8, 4, 0, 16};
    INSTANCE *mixed;
    DWORD i;

    begin("set info same set on the other provider");
    fill_set(&set_id, 4);
    result(PerfSetCounterSetInfo(extended, &set, sizeof set));
    begin("set info null provider");
    result(PerfSetCounterSetInfo(NULL, &set, sizeof set));
    begin("set info another provider guid");
    fill_set(&other_id, 4);
    set.provider = other_id;
    result(PerfSetCounterSetInfo(provider, &set, sizeof set));
    begin("set info mixed");
    fill_set(&mixed_id, 4);
    for (i = 0; i < 4; i++) {
        set.counters[i].type = types[i];
        set.counters[i].size = sizes[i];
        set.counters[i].attrib = 0;
    }
    result(PerfSetCounterSetInfo(provider, &set, sizeof set));
    begin("create mixed");
    mixed = PerfCreateInstance(provider, &mixed_id, name, 1);
    put_text(" made", mixed != NULL);
    if (mixed == NULL) {
        return;
    }
    dump(mixed, &mixed_id);
    for (i = 1; i <= 4; i++) {
        begin("mixed set ulong");
        result(PerfSetULongCounterValue(provider, mixed, i, i));
        begin("mixed set ulonglong");
        result(PerfSetULongLongCounterValue(provider, mixed, i, i + 0x100000000ull));
    }
    begin("set instance of another provider");
    result(PerfSetULongCounterValue(extended, mixed, 1, 1));
    begin("delete on another provider");
    result(PerfDeleteInstance(extended, mixed));
    begin("set info duplicate counter ids");
    fill_set(&twice_id, 4);
    set.counters[1].id = 1;
    result(PerfSetCounterSetInfo(provider, &set, sizeof set));
}

void entry(void) {
    static const WCHAR name[] = {'o', 'n', 'e', 0};
    static const WCHAR long_name[] = {'s', 'e', 'c', 'o', 'n', 'd', ' ', 'o', 'n', 'e', 0};
    static const WCHAR empty[] = {0};
    static const WCHAR upper_name[] = {'O', 'N', 'E', 0};
    static DWORD target = 7;
    HANDLE provider = NULL, extended = NULL, query = NULL;
    PROVIDER_CONTEXT context = {sizeof(PROVIDER_CONTEXT), 0, NULL, NULL, NULL, NULL};
    INSTANCE *first, *second, *third;
    IDENTIFIER identifiers[2];
    DATA_HEADER header[2];
    DWORD needed = 0;

    out = GetStdHandle((DWORD)-11);

    begin("start null guid");
    result(PerfStartProvider(NULL, NULL, &provider));
    begin("start null out");
    result(PerfStartProvider(&provider_id, NULL, NULL));
    begin("start");
    result(PerfStartProvider(&provider_id, NULL, &provider));
    put_text(" handle", provider != NULL);
    begin("start ex null context");
    result(PerfStartProviderEx(&provider_id, NULL, &extended));
    begin("start ex short context");
    context.size = sizeof context - 4;
    result(PerfStartProviderEx(&provider_id, &context, &extended));
    begin("start ex");
    context.size = sizeof context;
    result(PerfStartProviderEx(&provider_id, &context, &extended));
    put_text(" handle", extended != NULL);
    put_text(" same handle", extended == provider);

    begin("create before set info");
    first = PerfCreateInstance(provider, &set_id, name, 1);
    put_text(" made", first != NULL);
    put_text(" error", GetLastError());

    fill_set(&set_id, 4);
    begin("set info null");
    result(PerfSetCounterSetInfo(provider, NULL, sizeof set));
    begin("set info short");
    result(PerfSetCounterSetInfo(provider, &set, 39));
    begin("set info header only");
    result(PerfSetCounterSetInfo(provider, &set, 40));
    begin("set info one short");
    result(PerfSetCounterSetInfo(provider, &set, sizeof set - 1));
    begin("set info no counters");
    fill_set(&other_id, 0);
    result(PerfSetCounterSetInfo(provider, &set, sizeof set));
    fill_set(&set_id, 4);
    begin("set info");
    result(PerfSetCounterSetInfo(provider, &set, sizeof set));
    begin("set info again");
    result(PerfSetCounterSetInfo(provider, &set, sizeof set));

    begin("create null set");
    first = PerfCreateInstance(provider, NULL, name, 1);
    put_text(" made", first != NULL);
    put_text(" error", GetLastError());
    begin("create null name");
    first = PerfCreateInstance(provider, &set_id, NULL, 1);
    put_text(" made", first != NULL);
    put_text(" error", GetLastError());
    begin("create unknown set");
    first = PerfCreateInstance(provider, &other_id, name, 1);
    put_text(" made", first != NULL);
    put_text(" error", GetLastError());
    begin("create");
    first = PerfCreateInstance(provider, &set_id, name, 5);
    put_text(" made", first != NULL);
    put_text(" error", GetLastError());
    if (first == NULL) {
        ExitProcess(1);
    }
    dump(first, &target);
    begin("create same name and id");
    second = PerfCreateInstance(provider, &set_id, name, 5);
    put_text(" made", second != NULL);
    put_text(" error", GetLastError());
    put_text(" same block", second == first);
    begin("create longer name");
    second = PerfCreateInstance(provider, &set_id, long_name, 6);
    put_text(" made", second != NULL);
    put_text(" error", GetLastError());
    if (second != NULL) {
        dump(second, &target);
    }
    begin("create empty name");
    third = PerfCreateInstance(provider, &set_id, empty, 7);
    put_text(" made", third != NULL);
    put_text(" error", GetLastError());
    if (third != NULL) {
        dump(third, &target);
    }

    begin("create same name other id");
    third = PerfCreateInstance(provider, &set_id, name, 8);
    put_text(" made", third != NULL);
    put_text(" error", GetLastError());
    begin("create other name same id");
    third = PerfCreateInstance(provider, &set_id, long_name, 5);
    put_text(" made", third != NULL);
    put_text(" error", GetLastError());
    begin("create name in other case");
    third = PerfCreateInstance(provider, &set_id, upper_name, 5);
    put_text(" made", third != NULL);
    put_text(" error", GetLastError());
    begin("create null provider");
    third = PerfCreateInstance(NULL, &set_id, name, 9);
    put_text(" made", third != NULL);
    put_text(" error", GetLastError());
    mixed_sets(provider, extended);

    begin("set ulong");
    result(PerfSetULongCounterValue(provider, first, 1, 0x11223344));
    begin("set ulonglong");
    result(PerfSetULongLongCounterValue(provider, first, 2, 0x5566778899aabbccull));
    begin("set reference");
    result(PerfSetCounterRefValue(provider, first, 3, &target));
    begin("set fourth");
    result(PerfSetULongCounterValue(provider, first, 4, 9));
    dump(first, &target);
    begin("set ulong on large");
    result(PerfSetULongCounterValue(provider, first, 2, 1));
    begin("set ulonglong on dword");
    result(PerfSetULongLongCounterValue(provider, first, 1, 1));
    begin("set ulong on reference");
    result(PerfSetULongCounterValue(provider, first, 3, 1));
    begin("set reference on dword");
    result(PerfSetCounterRefValue(provider, first, 1, &target));
    begin("set unknown counter");
    result(PerfSetULongCounterValue(provider, first, 99, 1));
    begin("set null instance");
    result(PerfSetULongCounterValue(provider, NULL, 1, 1));
    begin("set null provider");
    result(PerfSetULongCounterValue(NULL, first, 1, 1));
    dump(first, &target);

    begin("open null out");
    result(PerfOpenQueryHandle(NULL, NULL));
    begin("open");
    result(PerfOpenQueryHandle(NULL, &query));
    put_text(" handle", query != NULL);
    identifiers[0].set = set_id;
    identifiers[0].status = 0x77;
    identifiers[0].size = sizeof identifiers[0];
    identifiers[0].counter = 1;
    identifiers[0].instance = 0xFFFFFFFF;
    identifiers[0].index = 0;
    identifiers[0].reserved = 0;
    identifiers[1] = identifiers[0];
    identifiers[1].set = other_id;
    begin("add null");
    result(PerfAddCounters(query, NULL, sizeof identifiers));
    begin("add short");
    result(PerfAddCounters(query, identifiers, 39));
    begin("add two");
    result(PerfAddCounters(query, identifiers, sizeof identifiers));
    put_text(" status 0", identifiers[0].status);
    put_text(" status 1", identifiers[1].status);
    begin("add bad size");
    identifiers[0].size = 16;
    identifiers[0].status = 0x77;
    result(PerfAddCounters(query, identifiers, sizeof identifiers[0]));
    put_text(" status 0", identifiers[0].status);
    begin("add empty");
    result(PerfAddCounters(query, identifiers, 0));
    begin("add size 44");
    identifiers[0].size = 44;
    identifiers[0].status = 0x77;
    result(PerfAddCounters(query, identifiers, 44));
    put_text(" status 0", identifiers[0].status);
    begin("add past the end");
    identifiers[0].size = 48;
    identifiers[0].status = 0x77;
    result(PerfAddCounters(query, identifiers, 40));
    put_text(" status 0", identifiers[0].status);
    begin("add null query");
    identifiers[0].size = 40;
    result(PerfAddCounters(NULL, identifiers, 40));
    begin("data null query");
    result(PerfQueryCounterData(NULL, header, sizeof header, &needed));
    begin("data no needed");
    result(PerfQueryCounterData(query, header, sizeof header, NULL));
    begin("data no buffer");
    result(PerfQueryCounterData(query, NULL, 0, &needed));
    put_text(" needed", needed);
    begin("data short");
    needed = 0;
    result(PerfQueryCounterData(query, header, 47, &needed));
    put_text(" needed", needed);
    begin("data");
    needed = 0;
    header[0].total = 0x77;
    result(PerfQueryCounterData(query, header, sizeof header, &needed));
    put_text(" needed", needed);
    put_text(" total", header[0].total);
    put_text(" counters", header[0].counters);
    put_text(" stamp", header[0].stamp != 0);
    put_text(" stamp100", header[0].stamp100 != 0);
    put_text(" frequency low", (DWORD)header[0].frequency);
    {
        /* 年は壁時計で変わるので、GetSystemTime と同じかを書く。 */
        unsigned short now[8];
        GetSystemTime(now);
        put_text(" year matches", header[0].time[0] == now[0]);
    }
    begin("close");
    result(PerfCloseQueryHandle(query));
    begin("close null");
    result(PerfCloseQueryHandle(NULL));

    begin("delete null instance");
    result(PerfDeleteInstance(provider, NULL));
    begin("delete");
    result(PerfDeleteInstance(provider, second));
    begin("stop with instances");
    result(PerfStopProvider(provider));
    begin("stop ex");
    result(PerfStopProvider(extended));
    begin("stop null");
    result(PerfStopProvider(NULL));
    ExitProcess(42);
}
