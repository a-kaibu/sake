#include "wasapi.h"
/*
 * 音の終端の縦断シナリオ (体験版 35b2 の FMOD の探し方): 列挙する物、終端の集まり、既定の終端、番号の文字列からの引き直し、
 * 名前の項目、向き、クライアントの起動。終端の数・番号・名前は機械ごとに違うので、出力の終端が一つ以上あることと、
 * 文字列の頭と空でないことだけを書く。入力の終端は無い機械もあるので尋ねない。
 */

static const KEY DESCRIPTION = {{0xa45c254eu, 0xdf1c, 0x4efd, {0x80, 0x20, 0x67, 0xd1, 0x46, 0xa8, 0x50, 0xe0}}, 2};
static const KEY FULL_NAME = {{0xa45c254eu, 0xdf1c, 0x4efd, {0x80, 0x20, 0x67, 0xd1, 0x46, 0xa8, 0x50, 0xe0}}, 14};
static const KEY ADAPTER = {{0x026e516eu, 0xb814, 0x414b, {0x83, 0xcd, 0x85, 0x6d, 0x6f, 0xef, 0x48, 0x22}}, 2};

static void *make(const char *name, DWORD context, const GUID *iid) {
    void *made = KEPT;
    SetLastError(1234u);
    answer(name, CoCreateInstance(&ENUMERATOR, NULL, context, iid, &made));
    pointer("made", made);
    return made;
}

static void *list(const char *name, void *enumerator, DWORD flow, DWORD state) {
    void *made = KEPT;
    DWORD many = 0x55;
    answer(name, SLOT(PICK, enumerator, ENUMERATOR_ENUM_AUDIO_ENDPOINTS)(enumerator, flow, state, &made));
    pointer("made", made);
    if (usable(made)) {
        answer("  count", SLOT(WORD_OUT, made, COLLECTION_GET_COUNT)(made, &many));
        line("  some", many != 0 && many != 0x55);
    }
    return made;
}

static void *chosen(const char *name, void *enumerator, DWORD flow, DWORD role) {
    void *made = KEPT;
    answer(name, SLOT(PICK, enumerator, ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT)(enumerator, flow, role, &made));
    pointer("made", made);
    return made;
}

static BOOL alike(const unsigned short *a, const unsigned short *b) {
    while (*a != 0 && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static unsigned short *identity(const char *name, void *device) {
    unsigned short *text = KEPT;
    char head[2] = {0, 0};
    DWORD i, many = 0;
    answer(name, SLOT(WORD_OUT, device, DEVICE_GET_ID)(device, &text));
    pointer("text", text);
    if (!usable(text)) {
        return text;
    }
    while (text[many] != 0) {
        many++;
    }
    line("  length", many);
    put("  head=");
    for (i = 0; i < 18 && i < many; i++) {
        head[0] = (char)text[i];
        put(head);
    }
    put("\r\n");
    return text;
}

static void value(const char *name, void *store, const KEY *key) {
    PROPERTY found = {0xEEEE, {0xAAAA, 0xBBBB, 0xCCCC}, {0x1111u}, 0x2222u};
    answer(name, SLOT(VALUE, store, STORE_GET_VALUE)(store, key, &found));
    line("  type", found.type);
    line("  reserved", found.reserved[0] | found.reserved[1] | found.reserved[2]);
    line("  filled", found.type == 31 && found.value.text != NULL && found.value.text[0] != 0);
    line("  more", found.more);
    answer("  clear", PropVariantClear(&found));
    line("  type", found.type);
    line("  word", found.value.word);
    line("  more", found.more);
}

static void open(const char *name, void *device, DWORD access) {
    void *store = KEPT;
    answer(name, SLOT(BY_NUMBER, device, DEVICE_OPEN_PROPERTY_STORE)(device, access, &store));
    pointer("store", store);
    if (!usable(store)) {
        return;
    }
    if (access == 0) {
        value(" description", store, &DESCRIPTION);
        value(" full", store, &FULL_NAME);
        value(" adapter", store, &ADAPTER);
        faces(" store", store);
    }
    answer("  release", release(store));
}

static void activate(const char *name, void *device, const GUID *iid, DWORD context) {
    void *made = KEPT;
    answer(name, SLOT(ACTIVATE, device, DEVICE_ACTIVATE)(device, iid, context, NULL, &made));
    pointer("made", made);
    if (usable(made)) {
        answer("  release", release(made));
    }
}

void entry(void) {
    void *enumerator, *other, *all, *device, *again, *endpoint = KEPT, *client = KEPT, *second = KEPT;
    unsigned short *name, *same;
    DWORD many = 0x55, flow = 0x55, state = 0x55;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapidev: start\r\n");
    make("cold", 0x17, &IID_ENUMERATOR);
    line("initialize", CoInitialize(NULL));
    /* 初期化の後の最初の成功の最後のエラーは、初めて動かした実行ファイルかどうかで変わるので書かない。 */
    line("first", CoCreateInstance(&ENUMERATOR, NULL, 0x17, &IID_ENUMERATOR, &enumerator));
    other = make("inprocess", 1, &IID_ENUMERATOR);
    line("same", other == enumerator);
    answer("other.release", release(other));
    other = make("unknown", 0x17, &IID_UNKNOWN);
    line("same", other == enumerator);
    answer("other.release", release(other));
    make("wrong", 0x17, &IID_DEVICE);
    make("server", 4, &IID_ENUMERATOR);
    faces("enumerator", enumerator);

    all = list("render", enumerator, 0, 1);
    other = list("render.again", enumerator, 0, 1);
    line("same", other == all);
    answer("other.release", release(other));
    other = list("both", enumerator, 2, 1);
    answer("other.release", release(other));
    other = list("states", enumerator, 0, 0xF);
    answer("other.release", release(other));
    list("flow.bad", enumerator, 3, 1);
    list("state.none", enumerator, 0, 0);
    list("state.bad", enumerator, 0, 0x10);
    answer("list.null", SLOT(PICK, enumerator, ENUMERATOR_ENUM_AUDIO_ENDPOINTS)(enumerator, 0, 1, NULL));
    faces("collection", all);
    answer("count.null", SLOT(WORD_OUT, all, COLLECTION_GET_COUNT)(all, NULL));
    SLOT(WORD_OUT, all, COLLECTION_GET_COUNT)(all, &many);
    device = KEPT;
    answer("item", SLOT(BY_NUMBER, all, COLLECTION_ITEM)(all, 0, &device));
    pointer("made", device);
    again = KEPT;
    answer("item.again", SLOT(BY_NUMBER, all, COLLECTION_ITEM)(all, 0, &again));
    line("same", again == device);
    answer("again.release", release(again));
    again = KEPT;
    answer("item.beyond", SLOT(BY_NUMBER, all, COLLECTION_ITEM)(all, many, &again));
    pointer("made", again);
    answer("item.null", SLOT(BY_NUMBER, all, COLLECTION_ITEM)(all, 0, NULL));
    answer("collection.release", release(all));
    faces("device", device);
    answer("device.release", release(device));

    device = chosen("default", enumerator, 0, 0);
    again = chosen("default.again", enumerator, 0, 0);
    line("same", again == device);
    answer("again.release", release(again));
    again = chosen("default.multimedia", enumerator, 0, 1);
    answer("again.release", release(again));
    again = chosen("default.talk", enumerator, 0, 2);
    answer("again.release", release(again));
    chosen("role.bad", enumerator, 0, 3);
    /* 両方の向きの最後のエラーは走らせるたびに変わるので書かない。 */
    again = KEPT;
    line("flow.both", SLOT(PICK, enumerator, ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT)(enumerator, 2, 0, &again));
    pointer("made", again);
    SetLastError(1234u);
    chosen("flow.bad", enumerator, 3, 0);
    answer("default.null", SLOT(PICK, enumerator, ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT)(enumerator, 0, 0, NULL));
    name = identity("id", device);
    same = identity("id.again", device);
    line("same", same == name);
    line("alike", alike(name, same));
    CoTaskMemFree(same);
    answer("id.null", SLOT(WORD_OUT, device, DEVICE_GET_ID)(device, NULL));
    answer("state", SLOT(WORD_OUT, device, DEVICE_GET_STATE)(device, &state));
    line("  state", state);
    answer("state.null", SLOT(WORD_OUT, device, DEVICE_GET_STATE)(device, NULL));
    again = KEPT;
    answer("named", SLOT(BY_NAME, enumerator, ENUMERATOR_GET_DEVICE)(enumerator, name, &again));
    pointer("made", again);
    line("same", again == device);
    same = identity("named.id", again);
    line("alike", alike(name, same));
    CoTaskMemFree(same);
    answer("again.release", release(again));
    again = KEPT;
    answer("named.bad", SLOT(BY_NAME, enumerator, ENUMERATOR_GET_DEVICE)(enumerator, U("nobody"), &again));
    pointer("made", again);
    name[20] = name[20] == '0' ? '1' : '0';
    again = KEPT;
    answer("named.other", SLOT(BY_NAME, enumerator, ENUMERATOR_GET_DEVICE)(enumerator, name, &again));
    pointer("made", again);
    CoTaskMemFree(name);
    again = KEPT;
    answer("named.null", SLOT(BY_NAME, enumerator, ENUMERATOR_GET_DEVICE)(enumerator, NULL, &again));
    pointer("made", again);

    answer("endpoint", SLOT(QUERY, device, QUERY_INTERFACE)(device, &IID_ENDPOINT, &endpoint));
    answer("flow", SLOT(WORD_OUT, endpoint, ENDPOINT_GET_DATA_FLOW)(endpoint, &flow));
    line("  flow", flow);
    answer("flow.null", SLOT(WORD_OUT, endpoint, ENDPOINT_GET_DATA_FLOW)(endpoint, NULL));
    faces("endpoint", endpoint);
    answer("endpoint.release", release(endpoint));
    open("open", device, 0);
    open("open.write", device, 1);
    open("open.both", device, 2);
    open("open.bad", device, 3);
    answer("open.null", SLOT(BY_NUMBER, device, DEVICE_OPEN_PROPERTY_STORE)(device, 0, NULL));

    answer("activate", SLOT(ACTIVATE, device, DEVICE_ACTIVATE)(device, &IID_CLIENT, 0x17, NULL, &client));
    pointer("made", client);
    answer("activate.again", SLOT(ACTIVATE, device, DEVICE_ACTIVATE)(device, &IID_CLIENT, 0x17, NULL, &second));
    line("same", client == second);
    answer("second.release", release(second));
    faces("client", client);
    activate("activate.inprocess", device, &IID_CLIENT, 1);
    activate("activate.server", device, &IID_CLIENT, 4);
    activate("activate.unknown", device, &IID_UNKNOWN, 0x17);
    activate("activate.wrong", device, &IID_RENDER, 0x17);
    answer("activate.null", SLOT(ACTIVATE, device, DEVICE_ACTIVATE)(device, &IID_CLIENT, 0x17, NULL, NULL));
    answer("client.release", release(client));
    answer("device.release", release(device));
    answer("enumerator.release", release(enumerator));
    CoUninitialize();
    put("wasapidev: end\r\n");
    ExitProcess(42);
}
