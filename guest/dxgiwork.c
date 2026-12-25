/*
 * IDXGIDevice の残りの方法: CreateSurface・QueryResourceResidency・OfferResources・ReclaimResources・EnqueueSetEvent。
 */
#include "d3d11.h"

static const IID IID_DEVICE = {0x54ec77fa, 0x1377, 0x44e6, {0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c}};
static const IID IID_SURFACE = {0xcafcb56c, 0x6ac3, 0x4889, {0xbf, 0x47, 0x9e, 0x23, 0xbb, 0xd2, 0x60, 0xec}};
static const IID IID_RESOURCE = {0x035f3ab4, 0x482e, 0x4e50, {0xb4, 0x1f, 0x8a, 0x7f, 0x8b, 0xd8, 0x96, 0x0b}};
static const IID IID_TEXTURE2D = {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}};

typedef DWORD(WINAPI *MAKE_SURFACE)(void *object, const DWORD *desc, DWORD many, DWORD usage, const void *shared, void **out);
typedef DWORD(WINAPI *RESIDENCY)(void *object, void **resources, DWORD *status, DWORD many);
typedef DWORD(WINAPI *OFFER)(void *object, DWORD many, void **resources, DWORD priority);
typedef DWORD(WINAPI *RECLAIM)(void *object, DWORD many, void **resources, DWORD *discarded);
typedef DWORD(WINAPI *ENQUEUE)(void *object, HANDLE event);
typedef DWORD(WINAPI *GET_BY)(void *object, const IID *iid, void **out);

typedef void(WINAPI *DESCRIBE)(void *object, void *out);

static void *dxgi;

static void before(void) { SetLastError(1234u); }

static void say(const char *name, DWORD answer) {
    DWORD error = GetLastError();
    put(name);
    put_value("hr", answer);
    put_value("error", error);
}

static void surface(const char *name, const DWORD *desc, DWORD many, DWORD usage, const void *shared) {
    void *made[3] = {(void *)0x11, (void *)0x11, (void *)0x11}, *texture = NULL;
    DWORD devices = count(device), i, words[11], got[5];
    before();
    say(name, SLOT(MAKE_SURFACE, dxgi, DXGI_DEVICE3_CREATE_SURFACE)(dxgi, desc, many, usage, shared, made));
    put_value("device", count(device) - devices);
    for (i = 0; i < 3; i++) {
        put_value("made", made[i] == NULL ? 0 : made[i] == (void *)0x11 ? 1 : 2);
    }
    done();
    for (i = 0; i < 3; i++) {
        if (made[i] == NULL || made[i] == (void *)0x11) {
            continue;
        }
        fill(got, sizeof got, 0xCC);
        put("  surface");
        put_value("desc", SLOT(GET, made[i], DXGI_SURFACE2_GET_DESC)(made[i], got));
        put_words(got, 5);
        if (SLOT(QUERY, made[i], QUERY_INTERFACE)(made[i], &IID_TEXTURE2D, &texture) == 0) {
            fill(words, sizeof words, 0xCC);
            SLOT(DESCRIBE, texture, 10)(texture, words);
            put_words(words, 11);
            SLOT(COUNT, texture, RELEASE)(texture);
        }
        put_value("count", count(made[i]));
        put_value("release", SLOT(COUNT, made[i], RELEASE)(made[i]));
        done();
    }
}

static void surfaces(void) {
    DWORD good[5] = {16, 8, 28, 1, 0}, desc[5];
    DWORD shared[1] = {0};
    DWORD i;
    static const DWORD USAGES[] = {0, 0x10, 0x20, 0x30, 0x40, 0x80, 0x100, 0x200, 0x400};
    surface("one", good, 1, 0x20, NULL);
    surface("two", good, 2, 0x20, NULL);
    surface("zero", good, 0, 0x20, NULL);
    for (i = 0; i < sizeof USAGES / sizeof USAGES[0]; i++) {
        put_value("usage", USAGES[i]);
        done();
        surface("usage", good, 1, USAGES[i], NULL);
    }
    surface("shared.empty", good, 1, 0x20, shared);
    for (i = 0; i < 5; i++) {
        DWORD k;
        for (k = 0; k < 5; k++) {
            desc[k] = good[k];
        }
        desc[i] = 0;
        put_value("zeroed", i);
        done();
        surface("zeroed", desc, 1, 0x20, NULL);
    }
    desc[0] = 16;
    desc[1] = 8;
    desc[2] = 45;
    desc[3] = 4;
    desc[4] = 0;
    surface("depth.msaa", desc, 1, 0x20, NULL);
    before();
    say("nulldesc", SLOT(MAKE_SURFACE, dxgi, DXGI_DEVICE3_CREATE_SURFACE)(dxgi, NULL, 1, 0x20, NULL, NULL));
    done();
    before();
    say("nullout", SLOT(MAKE_SURFACE, dxgi, DXGI_DEVICE3_CREATE_SURFACE)(dxgi, good, 1, 0x20, NULL, NULL));
    done();
}

static void residency(void) {
    static const DWORD plane[] = {4, 4, 1, 1, 28, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    static const DWORD staging[] = {4, 4, 1, 1, 28, 1, 0, USAGE_STAGING, 0, CPU_READ, 0};
    static const DWORD buffer[] = {64, USAGE_DEFAULT, BIND_VB, 0, 0, 0};
    void *made[3] = {NULL, NULL, NULL}, *asked[3] = {NULL, NULL, NULL}, *sources[3];
    DWORD status[4], discarded[4], i, k;
    static const DWORD PRIORITIES[] = {0, 1, 2, 3, 4};
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, plane, NULL, &made[0]);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, staging, NULL, &made[1]);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, buffer, NULL, &made[2]);
    for (i = 0; i < 3; i++) {
        SLOT(QUERY, made[i], QUERY_INTERFACE)(made[i], &IID_RESOURCE, &asked[i]);
    }
    fill(status, sizeof status, 0xCC);
    before();
    say("residency", SLOT(RESIDENCY, dxgi, DXGI_DEVICE3_QUERY_RESOURCE_RESIDENCY)(dxgi, asked, status, 3));
    put_words(status, 4);
    done();
    fill(status, sizeof status, 0xCC);
    before();
    say("residency.d3d11", SLOT(RESIDENCY, dxgi, DXGI_DEVICE3_QUERY_RESOURCE_RESIDENCY)(dxgi, made, status, 3));
    put_words(status, 4);
    done();
    fill(status, sizeof status, 0xCC);
    before();
    say("residency.zero", SLOT(RESIDENCY, dxgi, DXGI_DEVICE3_QUERY_RESOURCE_RESIDENCY)(dxgi, asked, status, 0));
    put_words(status, 4);
    done();
    before();
    say("residency.nulls", SLOT(RESIDENCY, dxgi, DXGI_DEVICE3_QUERY_RESOURCE_RESIDENCY)(dxgi, NULL, status, 1));
    done();
    before();
    say("residency.nullstatus", SLOT(RESIDENCY, dxgi, DXGI_DEVICE3_QUERY_RESOURCE_RESIDENCY)(dxgi, asked, NULL, 1));
    done();
    for (i = 0; i < 5; i++) {
        for (k = 0; k < 3; k++) {
            sources[0] = asked[k];
            put_value("kind", k);
            put_value("priority", PRIORITIES[i]);
            before();
            say("offer", SLOT(OFFER, dxgi, DXGI_DEVICE3_OFFER_RESOURCES)(dxgi, 1, sources, PRIORITIES[i]));
            done();
            fill(discarded, sizeof discarded, 0xCC);
            before();
            say("reclaim", SLOT(RECLAIM, dxgi, DXGI_DEVICE3_RECLAIM_RESOURCES)(dxgi, 1, sources, discarded));
            put_words(discarded, 2);
            done();
        }
    }
    before();
    say("offer.all", SLOT(OFFER, dxgi, DXGI_DEVICE3_OFFER_RESOURCES)(dxgi, 3, asked, 2));
    done();
    before();
    say("offer.again", SLOT(OFFER, dxgi, DXGI_DEVICE3_OFFER_RESOURCES)(dxgi, 3, asked, 2));
    done();
    fill(discarded, sizeof discarded, 0xCC);
    before();
    say("reclaim.all", SLOT(RECLAIM, dxgi, DXGI_DEVICE3_RECLAIM_RESOURCES)(dxgi, 3, asked, discarded));
    put_words(discarded, 4);
    done();
    fill(discarded, sizeof discarded, 0xCC);
    before();
    say("reclaim.again", SLOT(RECLAIM, dxgi, DXGI_DEVICE3_RECLAIM_RESOURCES)(dxgi, 3, asked, discarded));
    put_words(discarded, 4);
    done();
    before();
    say("reclaim.nullout", SLOT(RECLAIM, dxgi, DXGI_DEVICE3_RECLAIM_RESOURCES)(dxgi, 1, asked, NULL));
    done();
    before();
    say("offer.zero", SLOT(OFFER, dxgi, DXGI_DEVICE3_OFFER_RESOURCES)(dxgi, 0, asked, 2));
    done();
    before();
    say("offer.null", SLOT(OFFER, dxgi, DXGI_DEVICE3_OFFER_RESOURCES)(dxgi, 1, NULL, 2));
    done();
}

static void events(void) {
    HANDLE event = CreateEventA(NULL, 1, 0, NULL);
    before();
    say("enqueue", SLOT(ENQUEUE, dxgi, DXGI_DEVICE3_ENQUEUE_SET_EVENT)(dxgi, event));
    put_value("wait", WaitForSingleObject(event, 5000));
    done();
    before();
    say("enqueue.null", SLOT(ENQUEUE, dxgi, DXGI_DEVICE3_ENQUEUE_SET_EVENT)(dxgi, NULL));
    done();
    before();
    say("enqueue.junk", SLOT(ENQUEUE, dxgi, DXGI_DEVICE3_ENQUEUE_SET_EVENT)(dxgi, (HANDLE)0x1234));
    done();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_device();
    SLOT(QUERY, device, QUERY_INTERFACE)(device, &IID_DEVICE, &dxgi);
    surfaces();
    residency();
    events();
    put("dxgiwork: end\r\n");
    ExitProcess(42);
}
