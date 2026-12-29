/* DirectShow のゲストに共通の、ピンとその持ち主のフィルタへ尋ねること。 */
#ifndef SAKE_GUEST_DSPEER_H
#define SAKE_GUEST_DSPEER_H
#include "dsscene.h"

static void ask(const char *name, const char *what, HRESULT hr) { t(MAIN, name); res(what, hr); }
/* ピン `peer` へ尋ねられること。`mine` は自分のピン、`type` は受けるか尋ねる型。見出しの頭は `name`。 */
static void peer_facts(const char *name, void *peer, void *mine, const MEDIA *asked) {
    void *filter = NULL, *to = NULL, *types = NULL, *quality = NULL, *input = NULL;
    MEDIA *type = NULL;
    MEDIA connected = {0};
    DWORD info[70], way = 9, got = 0;
    WCH *id = NULL;
    BYTE label[260];
    GUID clsid = {0};
    if (peer == NULL) { say("no peer"); return; }
    ask(name, ".QueryPinInfo", CALL2(peer, 8, info));
    filter = *(void **)info;
    t(MAIN, " name="); wide(MAIN, (WCH *)&info[2]); f(MAIN, "dir", info[1]); end(MAIN);
    ask(name, ".QueryDirection", CALL2(peer, 9, &way)); f(MAIN, "dir", way); end(MAIN);
    ask(name, ".QueryId", CALL2(peer, 10, &id));
    if (id != NULL) { t(MAIN, " id="); wide(MAIN, id); end(MAIN); CoTaskMemFree(id); }
    ask(name, ".ConnectedTo", CALL2(peer, 6, &to)); f(MAIN, "me", to == mine); end(MAIN);
    if (to != NULL) { RELEASE(to); }
    ask(name, ".ConnectionMediaType", CALL2(peer, 7, &connected)); media(MAIN, &connected); end(MAIN);
    if (connected.data != NULL) { CoTaskMemFree(connected.data); }
    ask(name, ".QueryAccept", CALL2(peer, 11, asked));
    ask(name, ".EnumMediaTypes", CALL2(peer, 12, &types));
    while (types != NULL && CALL4(types, 3, 1, &type, &got) == S_OK) { media(MAIN, type); end(MAIN); CoTaskMemFree(type->data); CoTaskMemFree(type); }
    if (types != NULL) { RELEASE(types); }
    ask(name, " IQualityControl", CALL3(peer, 0, &IID_QUALITY, &quality));
    if (quality != NULL) { RELEASE(quality); }
    ask(name, " IMemInputPin", CALL3(peer, 0, &IID_MEM_INPUT, &input));
    if (input != NULL) { RELEASE(input); }
    if (filter != NULL) {
        ask(name, " filter", CALL2(filter, 12, label)); t(MAIN, " name="); wide(MAIN, (WCH *)label); f(MAIN, "graph", *(void **)(label + 256) != NULL); end(MAIN);
        if (*(void **)(label + 256) != NULL) { RELEASE(*(void **)(label + 256)); }
        ask(name, " filter class", CALL2(filter, 3, &clsid)); g(MAIN, &clsid); end(MAIN);
        RELEASE(filter);
    }
}
#endif
