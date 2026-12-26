/*
 * ID3D11ClassLinkage と ID3D11ClassInstance の答え: 作る、結び付けを渡したシェーダの作成、型の名前からのインスタンス、
 * 説明と名前、無い名前のインスタンス、参照の数。
 */
#include "d3d11paint.h"

typedef DWORD(WINAPI *LINKAGE)(void *device, void **out);
typedef DWORD(WINAPI *INSTANCE)(void *linkage, const char *name, DWORD buffer, DWORD vector, DWORD texture, DWORD sampler, void **out);
typedef DWORD(WINAPI *FIND)(void *linkage, const char *name, DWORD index, void **out);
typedef void(WINAPI *NAME)(void *instance, char *into, DWORD *length);
typedef void(WINAPI *GIVE)(void *object, void **out);
typedef DWORD(WINAPI *ASK)(void *object, const IID *iid, void **out);

enum { CHILD_GET_DEVICE = 3, LINKAGE_GET_CLASS_INSTANCE = 7, LINKAGE_CREATE_CLASS_INSTANCE, INSTANCE_GET_LINKAGE = 7, INSTANCE_GET_DESC, INSTANCE_GET_INSTANCE_NAME, INSTANCE_GET_TYPE_NAME };

static const IID IID_CHILD = {0x1841e5c8, 0x16b0, 0x489b, {0xbc, 0xc8, 0x44, 0xcf, 0xb0, 0xd5, 0xde, 0xae}};
static const IID IID_INSTANCE = {0xa6cd7faa, 0xb0b7, 0x4a2f, {0x94, 0x36, 0x86, 0x62, 0xa6, 0x57, 0x97, 0xcb}};
static const IID IID_LINKAGE = {0xddf57cba, 0x9543, 0x46e4, {0xa1, 0x2b, 0xf2, 0x07, 0xa0, 0xfe, 0x7f, 0xed}};

static DWORD references(void *object) {
    SLOT(COUNT, object, ADD_REF)(object);
    return SLOT(COUNT, object, RELEASE)(object);
}

static void asks(const char *name, void *object, const IID *iid) {
    void *found = (void *)0x11;
    DWORD answer = SLOT(ASK, object, 0)(object, iid, &found);
    put(name);
    put_value("hr", answer);
    if (answer == 0) {
        put_value("same", found == object);
        SLOT(COUNT, found, RELEASE)(found);
    } else {
        put_value("out", (DWORD)found);
    }
    done();
}

static void text(const char *name, void *instance, DWORD slot, DWORD room, int buffer) {
    static char into[64];
    DWORD length = room;
    fill(into, sizeof into, 0xCC);
    SLOT(NAME, instance, slot)(instance, buffer ? into : NULL, &length);
    put(name);
    put_value("length", length);
    put_words((const DWORD *)into, 4);
    done();
}

static void described(const char *name, void *instance) {
    DWORD desc[10];
    fill(desc, sizeof desc, 0xCC);
    SLOT(DESC, instance, INSTANCE_GET_DESC)(instance, desc);
    put(name);
    put_words(desc, 10);
    done();
}

static void *made(const char *name, void *linkage, const char *type, DWORD buffer, DWORD vector, DWORD texture, DWORD sampler) {
    void *instance = (void *)0x11;
    DWORD answer = SLOT(INSTANCE, linkage, LINKAGE_CREATE_CLASS_INSTANCE)(linkage, type, buffer, vector, texture, sampler, &instance);
    put(name);
    put_value("hr", answer);
    if (answer != 0) {
        put_value("out", (DWORD)instance);
        done();
        return NULL;
    }
    put_value("count", references(instance));
    put_value("linkage", references(linkage));
    put_value("device", references(device));
    done();
    return instance;
}

static void looked(const char *name, void *linkage, const char *type, DWORD index) {
    void *found = (void *)0x11;
    DWORD answer = SLOT(FIND, linkage, LINKAGE_GET_CLASS_INSTANCE)(linkage, type, index, &found);
    put(name);
    put_value("hr", answer);
    if (answer != 0) {
        put_value("out", (DWORD)found);
        done();
        return;
    }
    put_value("count", references(found));
    put_value("device", references(device));
    done();
    described(" desc", found);
    text(" name", found, INSTANCE_GET_INSTANCE_NAME, 64, 1);
    text(" type", found, INSTANCE_GET_TYPE_NAME, 64, 1);
    put_value(" left", SLOT(COUNT, found, RELEASE)(found));
    put_value("device", references(device));
    done();
}

static void limit(const char *name, void *linkage, const char *type, DWORD buffer, DWORD vector, DWORD texture, DWORD sampler) {
    void *instance = (void *)0x11;
    DWORD answer = SLOT(INSTANCE, linkage, LINKAGE_CREATE_CLASS_INSTANCE)(linkage, type, buffer, vector, texture, sampler, &instance);
    put(name);
    put_value("hr", answer);
    done();
    if (answer == 0) {
        described(" desc", instance);
        SLOT(COUNT, instance, RELEASE)(instance);
    }
}

static void shaded(const char *name, void *linkage, void **shader, void *like) {
    DWORD answer = DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, PS_PASS, sizeof PS_PASS, linkage, shader);
    put(name);
    put_value("hr", answer);
    put_value("same", *shader == like);
    put_value("count", references(*shader));
    if (linkage != NULL) {
        put_value("linkage", references(linkage));
    }
    put_value("device", references(device));
    done();
}

void entry(void) {
    void *linkage = NULL, *other = NULL, *plain = NULL, *linked = NULL, *second = NULL, *third = NULL, *found = NULL;
    void *first, *again, *back;
    DWORD answer;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_device();
    line("device.count", references(device));
    answer = DEV(LINKAGE, DEVICE3_CREATE_CLASS_LINKAGE)(device, &linkage);
    put("linkage");
    put_value("hr", answer);
    put_value("count", references(linkage));
    put_value("device", references(device));
    done();
    line("linkage.other", DEV(LINKAGE, DEVICE3_CREATE_CLASS_LINKAGE)(device, &other));
    line("linkage.distinct", other != linkage);
    asks("ask.linkage", linkage, &IID_LINKAGE);
    asks("ask.child", linkage, &IID_CHILD);
    asks("ask.instance", linkage, &IID_INSTANCE);
    SLOT(GIVE, linkage, CHILD_GET_DEVICE)(linkage, &back);
    line("linkage.device", back == device);
    SLOT(COUNT, back, RELEASE)(back);
    shaded("plain", NULL, &plain, NULL);
    shaded("linked", linkage, &linked, plain);
    shaded("linked.again", linkage, &second, linked);
    shaded("linked.other", other, &third, linked);
    found = (void *)0x11;
    answer = SLOT(FIND, linkage, LINKAGE_GET_CLASS_INSTANCE)(linkage, "missing", 0, &found);
    put("get.missing");
    put_value("hr", answer);
    put_value("out", (DWORD)found);
    done();
    first = made("make", linkage, "Red", 0, 0, 0, 0);
    again = made("make.again", linkage, "Red", 1, 2, 3, 4);
    line("make.distinct", first != again);
    described("desc", first);
    described("desc.again", again);
    text("name.query", first, INSTANCE_GET_INSTANCE_NAME, 0, 0);
    text("name.read", first, INSTANCE_GET_INSTANCE_NAME, 64, 1);
    text("type.query", first, INSTANCE_GET_TYPE_NAME, 0, 0);
    text("type.read", first, INSTANCE_GET_TYPE_NAME, 64, 1);
    text("type.short", first, INSTANCE_GET_TYPE_NAME, 2, 1);
    text("type.exact", first, INSTANCE_GET_TYPE_NAME, 3, 1);
    text("type.zero", first, INSTANCE_GET_TYPE_NAME, 0, 1);
    SLOT(GIVE, first, INSTANCE_GET_LINKAGE)(first, &back);
    line("instance.linkage", back == linkage);
    SLOT(COUNT, back, RELEASE)(back);
    SLOT(GIVE, first, CHILD_GET_DEVICE)(first, &back);
    line("instance.device", back == device);
    SLOT(COUNT, back, RELEASE)(back);
    asks("ask.made", first, &IID_INSTANCE);
    asks("ask.made.child", first, &IID_CHILD);
    looked("get.made", linkage, "Red", 0);
    looked("get.again", linkage, "Red", 0);
    looked("get.index", linkage, "Red", 5);
    looked("get.huge", linkage, "Other", 0xFFFFFFFF);
    looked("get.empty", linkage, "", 0);
    limit("type.empty", linkage, "", 0, 0, 0, 0);
    limit("buffer.13", linkage, "Red", 13, 0, 0, 0);
    limit("buffer.14", linkage, "Red", 14, 0, 0, 0);
    limit("buffer.15", linkage, "Red", 15, 0, 0, 0);
    limit("vector.4095", linkage, "Red", 0, 4095, 0, 0);
    limit("vector.4096", linkage, "Red", 0, 4096, 0, 0);
    limit("vector.65536", linkage, "Red", 0, 65536, 0, 0);
    limit("texture.127", linkage, "Red", 0, 0, 127, 0);
    limit("texture.128", linkage, "Red", 0, 0, 128, 0);
    limit("sampler.15", linkage, "Red", 0, 0, 0, 15);
    limit("sampler.16", linkage, "Red", 0, 0, 0, 16);
    limit("buffer.all", linkage, "Red", 0xFFFFFFFF, 0, 0, 0);
    /* 名前の番号は結び付きごとに、初めて使った順。拒んだ呼び出しは数えない。 */
    looked("other.b", other, "b", 0);
    looked("other.a", other, "a", 0);
    looked("other.B", other, "B", 0);
    looked("other.b.again", other, "b", 1);
    limit("other.type.x", other, "x", 0, 0, 0, 0);
    limit("other.type.refused", other, "refused", 14, 0, 0, 0);
    limit("other.type.y", other, "y", 0, 0, 0, 0);
    limit("other.type.x.again", other, "x", 0, 0, 0, 0);
    looked("index.255", other, "a", 255);
    looked("index.256", other, "a", 256);
    looked("index.65535", other, "a", 65535);
    looked("index.65536", other, "a", 65536);
    looked("index.big", other, "a", 0x7FFFFFFF);
    looked("index.sign", other, "a", 0x80000000);
    looked("other.after", other, "c", 0);
    {
        DWORD low = 256, high = 65535;
        while (high - low > 1) {
            DWORD middle = (low + high) / 2;
            void *tried = NULL;
            if (SLOT(FIND, other, LINKAGE_GET_CLASS_INSTANCE)(other, "a", middle, &tried) == 0) {
                SLOT(COUNT, tried, RELEASE)(tried);
                low = middle;
            } else {
                high = middle;
            }
        }
        line("index.most", low);
        /* インスタンスが生きている間に結び付きを放す。 */
        again = made("kept", other, "z", 0, 0, 0, 0);
        line("kept.release", SLOT(COUNT, other, RELEASE)(other));
        SLOT(GIVE, again, INSTANCE_GET_LINKAGE)(again, &back);
        put("kept.linkage");
        put_value("same", back == other);
        put_value("count", references(back));
        put_value("left", SLOT(COUNT, back, RELEASE)(back));
        put_value("device", references(device));
        done();
        line("kept.last", SLOT(COUNT, again, RELEASE)(again));
        line("kept.device", references(device));
    }
    line("release.first", SLOT(COUNT, first, RELEASE)(first));
    line("release.linkage", SLOT(COUNT, linkage, RELEASE)(linkage));
    line("release.device", references(device));
    ExitProcess(42);
}
