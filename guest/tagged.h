/*
 * 物の番地のデータ (SetPrivateDataInterface) を付ける試験の、付ける名前と、呼ばれた順を書く物。
 *
 * 先に win.h と dxgi.h (d3d11.h) を読み込む。
 */
#ifndef TAGGED_H
#define TAGGED_H

typedef DWORD(WINAPI *PRIVATE_SET)(void *object, const IID *name, DWORD size, const void *data);
typedef DWORD(WINAPI *PRIVATE_GET)(void *object, const IID *name, DWORD *size, void *data);
typedef DWORD(WINAPI *PRIVATE_KEEP)(void *object, const IID *name, void *kept);

static const IID NAME = {0x429b8c22, 0x9188, 0x4b0c, {0x87, 0x42, 0xac, 0xb0, 0xbf, 0x85, 0xc2, 0x01}};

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

#endif
