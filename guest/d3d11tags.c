/*
 * Direct3D 11 の物に付ける札: 物の番地のデータ、追い出しの優先度、段の下限、例外の旗、印、数え上げの説明。
 *
 * - SetPrivateDataInterface が渡した物の AddRef と Release をいつ呼ぶか。
 * - SetEvictionPriority の値を、どの資源がそのまま返すか。
 * - SetResourceMinLOD の値と、結び付けや旗との関わり。
 * - ID3DUserDefinedAnnotation と文脈の印の、道具の無い時の答え。
 */
#include "d3d11.h"

/* 浮動小数点を使う obj が求める印。 */
int _fltused = 0;

typedef DWORD(WINAPI *PRIVATE_SET)(void *object, const IID *name, DWORD size, const void *data);
typedef DWORD(WINAPI *PRIVATE_GET)(void *object, const IID *name, DWORD *size, void *data);
typedef DWORD(WINAPI *PRIVATE_KEEP)(void *object, const IID *name, void *kept);
typedef void(WINAPI *PRIORITY)(void *object, DWORD priority);
typedef void(WINAPI *LEVEL_SET)(void *context, void *resource, float level);
typedef float(WINAPI *LEVEL_GET)(void *context, void *resource);
typedef DWORD(WINAPI *WORD_CALL)(void *object, DWORD value);
typedef DWORD(WINAPI *TEXT_CALL)(void *object, const unsigned short *text);
typedef void(WINAPI *TEXT_VALUE)(void *object, const unsigned short *text, DWORD value);
typedef void(WINAPI *PLAIN_CALL)(void *object);

static const IID NAME = {0x429b8c22, 0x9188, 0x4b0c, {0x87, 0x42, 0xac, 0xb0, 0xbf, 0x85, 0xc2, 0x01}};
static const IID IID_ANNOTATION = {0xb2daad8b, 0x03d4, 0x4dbf, {0x95, 0xeb, 0x32, 0xab, 0x4b, 0x63, 0xd0, 0xab}};

/* 呼ばれた順を書く物。QueryInterface は呼ばれたら q を書いて断る。 */
typedef struct {
    void *const *table;
    DWORD references;
    const char *name;
} PROBE;

static DWORD WINAPI probe_query(PROBE *probe, const IID *iid, void **into) {
    (void)iid;
    *into = NULL;
    put(" q");
    put(probe->name);
    return 0x80004002;
}

static DWORD WINAPI probe_keep(PROBE *probe) {
    probe->references++;
    put(" +");
    put(probe->name);
    return probe->references;
}

static DWORD WINAPI probe_drop(PROBE *probe) {
    probe->references--;
    put(" -");
    put(probe->name);
    return probe->references;
}

static void *const TABLE[3] = {(void *)probe_query, (void *)probe_keep, (void *)probe_drop};
static PROBE first = {TABLE, 1, "a"}, second = {TABLE, 1, "b"};

/* 付けたデータを `room` バイトの入れ物で取る。取った番地が物なら手放す。 */
static void get(const char *name, void *object, DWORD room, BOOL place) {
    DWORD size = room, answer;
    void *data[2] = {(void *)0x11, (void *)0x11};
    put(name);
    answer = SLOT(PRIVATE_GET, object, CHILD_GET_PRIVATE)(object, &NAME, &size, place ? data : NULL);
    put_value("hr", answer);
    put_value("size", size);
    put(data[0] == &first ? " a" : data[0] == &second ? " b" : data[0] == (void *)0x11 ? " ." : " ?");
    if (data[0] == &first || data[0] == &second) {
        SLOT(COUNT, data[0], RELEASE)(data[0]);
    }
    done();
}

static void keep(const char *name, void *object, void *kept) {
    put(name);
    put_value("hr", SLOT(PRIVATE_KEEP, object, CHILD_SET_PRIVATE_INTERFACE)(object, &NAME, kept));
    done();
}

static void data(const char *name, void *object, DWORD size, const void *bytes) {
    put(name);
    put_value("hr", SLOT(PRIVATE_SET, object, CHILD_SET_PRIVATE)(object, &NAME, size, bytes));
    done();
}

/* 物の番地のデータの、置き換えと取り出しと後始末。 */
static void interfaces(void *object) {
    keep("keep.null", object, NULL);
    keep("keep.first", object, &first);
    get("get.ask", object, 0, FALSE);
    get("get.short", object, 3, TRUE);
    get("get.exact", object, 4, TRUE);
    get("get.wide", object, 8, TRUE);
    keep("keep.again", object, &first);
    keep("keep.second", object, &second);
    get("get.second", object, 4, TRUE);
    data("data.over", object, 4, "wxyz");
    get("get.bytes", object, 4, TRUE);
    keep("keep.over.data", object, &first);
    keep("keep.gone", object, NULL);
    get("get.gone", object, 4, TRUE);
    keep("keep.last", object, &first);
    data("data.remove", object, 0, NULL);
    keep("keep.last", object, &first);
}

/* 他の種類の物の、付けて、物が消えるまで。 */
static void short_life(const char *name, void *object) {
    put(name);
    put_value("hr", SLOT(PRIVATE_KEEP, object, CHILD_SET_PRIVATE_INTERFACE)(object, &NAME, &second));
    put_value("release", SLOT(COUNT, object, RELEASE)(object));
    done();
}

static void priorities(const char *name, void *resource) {
    static const DWORD VALUES[] = {0x28000000, 0x50000000, 0x78000000, 0xA0000000, 0xC8000000, 0, 1, 0x78000001, 0xFFFFFFFF};
    DWORD i;
    put(name);
    put_value("first", SLOT(COUNT, resource, RESOURCE_GET_PRIORITY)(resource));
    for (i = 0; i < sizeof VALUES / sizeof VALUES[0]; i++) {
        SLOT(PRIORITY, resource, RESOURCE_SET_PRIORITY)(resource, VALUES[i]);
        put(" ");
        put_hex(SLOT(COUNT, resource, RESOURCE_GET_PRIORITY)(resource));
    }
    done();
}

static void level(const char *name, void *resource) {
    static const DWORD VALUES[] = {0, 0x3F800000, 0x3FC00000, 0x40400000, 0x42C80000, 0xBF800000, 0x7F800000, 0x7FC00000, 0x40000000, 0xFF800000, 0xFFC00000, 0x80000000, 0x00000001, 0x3F800000, 0x80000001, 0x007FFFFF, 0x807FFFFF, 0x00800000, 0x80800000, 0xFFFFFFFF, 0x7F7FFFFF, 0xFF7FFFFF};
    DWORD i;
    put(name);
    for (i = 0; i < sizeof VALUES / sizeof VALUES[0]; i++) {
        union {
            DWORD bits;
            float value;
        } into, back;
        into.bits = VALUES[i];
        SLOT(LEVEL_SET, context, CONTEXT2_SET_RESOURCE_MIN_LOD)(context, resource, into.value);
        back.value = SLOT(LEVEL_GET, context, CONTEXT2_GET_RESOURCE_MIN_LOD)(context, resource);
        put(" ");
        put_hex(back.bits);
    }
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
}

static void exceptions(void) {
    static const DWORD VALUES[] = {1, 0, 2, 3, 0xFFFFFFFF};
    DWORD i;
    put("exceptions");
    put_value("first", SLOT(COUNT, device, DEVICE3_GET_EXCEPTION_MODE)(device));
    done();
    for (i = 0; i < sizeof VALUES / sizeof VALUES[0]; i++) {
        put("exception");
        put_value("flags", VALUES[i]);
        put_value("hr", SLOT(WORD_CALL, device, DEVICE3_SET_EXCEPTION_MODE)(device, VALUES[i]));
        put_value("now", SLOT(COUNT, device, DEVICE3_GET_EXCEPTION_MODE)(device));
        done();
    }
    SLOT(WORD_CALL, device, DEVICE3_SET_EXCEPTION_MODE)(device, 0);
}

static void marks(void) {
    static const unsigned short TEXT[] = {'m', 0};
    void *annotation = NULL;
    SLOT(QUERY, context, QUERY_INTERFACE)(context, &IID_ANNOTATION, &annotation);
    put("marks");
    put_value("status", SLOT(COUNT, annotation, 6)(annotation));
    put_value("begin", SLOT(TEXT_CALL, annotation, 3)(annotation, TEXT));
    put_value("begin", SLOT(TEXT_CALL, annotation, 3)(annotation, TEXT));
    SLOT(TEXT_CALL, annotation, 5)(annotation, TEXT);
    put_value("end", SLOT(COUNT, annotation, 4)(annotation));
    put_value("end", SLOT(COUNT, annotation, 4)(annotation));
    put_value("end", SLOT(COUNT, annotation, 4)(annotation));
    SLOT(COUNT, annotation, RELEASE)(annotation);
    put_value("enabled", SLOT(COUNT, context, CONTEXT2_IS_ANNOTATION_ENABLED)(context));
    SLOT(TEXT_VALUE, context, CONTEXT2_SET_MARKER_INT)(context, TEXT, 1);
    SLOT(TEXT_VALUE, context, CONTEXT2_BEGIN_EVENT_INT)(context, TEXT, 2);
    SLOT(PLAIN_CALL, context, CONTEXT2_END_EVENT)(context);
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
}

static void counters(void) {
    typedef void(WINAPI *INFO)(void *device, void *info);
    typedef DWORD(WINAPI *CHECK)(void *device, const DWORD *desc, DWORD *type, DWORD *active, char *name, DWORD *names, char *units, DWORD *unit, char *text, DWORD *texts);
    static const DWORD KINDS[] = {0, 1, 0x40000000, 0xFFFFFFFF};
    DWORD info[3] = {0x11, 0x11, 0x11}, i;
    SLOT(INFO, device, DEVICE3_CHECK_COUNTER_INFO)(device, info);
    put("counter.info");
    put_words(info, 3);
    done();
    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        DWORD desc[2], type = 0x11, active = 0x11, sizes[3] = {8, 8, 8};
        static char text[3][8];
        void *made = (void *)0x11;
        fill(text, sizeof text, 'z');
        text[0][7] = 0;
        desc[0] = KINDS[i];
        desc[1] = 0;
        put("counter");
        put_value("kind", desc[0]);
        put_value("hr", SLOT(CHECK, device, DEVICE3_CHECK_COUNTER)(device, desc, &type, &active, text[0], &sizes[0], text[1], &sizes[1], text[2], &sizes[2]));
        put_value("type", type);
        put_value("active", active);
        put_words(sizes, 3);
        put(" ");
        put(text[0]);
        put_value("make", SLOT(MAKE, device, DEVICE3_CREATE_COUNTER)(device, desc, &made));
        put_value("out", (DWORD)made);
        made = (void *)0x11;
        desc[1] = 1;
        put_value("flags", SLOT(MAKE, device, DEVICE3_CREATE_COUNTER)(device, desc, &made));
        put_value("out", (DWORD)made);
        put_value("only", SLOT(MAKE, device, DEVICE3_CREATE_COUNTER)(device, desc, NULL));
        done();
    }
}

void entry(void) {
    static const DWORD PLANE[11] = {16, 16, 0, 1, 28, 1, 0, USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, 0};
    static const DWORD CLAMPED[11] = {16, 16, 0, 1, 28, 1, 0, USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, 0x80};
    static const DWORD VOLUME[9] = {8, 8, 8, 1, 28, USAGE_DEFAULT, BIND_SRV, 0, 0};
    static const DWORD DATA[6] = {64, USAGE_DEFAULT, BIND_VB, 0, 0, 0};
    static const DWORD SAMPLER[13] = {0x15, 3, 3, 3, 0, 1, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    static const DWORD QUERY_KIND[2] = {0, 0};
    void *plane = NULL, *clamped = NULL, *volume = NULL, *buffer = NULL, *view = NULL, *sampler = NULL, *query = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11tags: start\r\n");
    open_device();
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, PLANE, NULL, &plane);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, CLAMPED, NULL, &clamped);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D)(device, VOLUME, NULL, &volume);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, DATA, NULL, &buffer);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, plane, NULL, &view);
    SLOT(MAKE, device, DEVICE3_CREATE_SAMPLER_STATE)(device, SAMPLER, &sampler);
    SLOT(MAKE, device, DEVICE3_CREATE_QUERY)(device, QUERY_KIND, &query);
    interfaces(plane);
    priorities("priority.plane", plane);
    priorities("priority.volume", volume);
    priorities("priority.buffer", buffer);
    level("level.plane", plane);
    level("level.clamped", clamped);
    exceptions();
    marks();
    counters();
    short_life("life.view", view);
    short_life("life.sampler", sampler);
    short_life("life.query", query);
    short_life("life.buffer", buffer);
    short_life("life.volume", volume);
    short_life("life.clamped", clamped);
    short_life("life.plane", plane);
    put("context");
    put_value("hr", SLOT(PRIVATE_KEEP, context, CONTEXT2_SET_PRIVATE_DATA_INTERFACE)(context, &NAME, &second));
    done();
    put("device");
    put_value("hr", SLOT(PRIVATE_KEEP, device, DEVICE3_SET_PRIVATE_DATA_INTERFACE)(device, &NAME, &first));
    done();
    put_value("context.release", SLOT(COUNT, context, RELEASE)(context));
    done();
    put_value("device.release", SLOT(COUNT, device, RELEASE)(device));
    put_value("first", first.references);
    put_value("second", second.references);
    put("\r\nd3d11tags: end\r\n");
    ExitProcess(42);
}
