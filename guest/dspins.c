/*
 * DirectShow の MPEG-1 の分け手の入口のピンが、つなぐ前とつないだ後に答えること (体験版 47d8 の BGI.exe の源の基底のクラスは、
 * つなぐ前に相手の受ける型を数え上げる)。
 */
#include "dspeer.h"

static PART source, video;

static BOOL rgb(const MEDIA *type) { return same(&type->major, &TYPE_VIDEO) && same(&type->sub, &SUB_RGB24) && same(&type->format, &FORMAT_VIDEO); }

/* 型を少しずつ替えて、受けるかを尋ねる。 */
static void accepts(void *pin) {
    static const struct { const char *name; DWORD major, sub; } KINDS[] = {
        {" system", 0xe436eb83u, 0xe436eb84u}, {" video CD", 0xe436eb83u, 0xe436eb85u}, {" video", 0xe436eb83u, 0xe436eb86u}, {" audio", 0xe436eb83u, 0xe436eb87u},
        {" no subtype", 0xe436eb83u, 0}, {" other", 0xe436eb83u, 0xe436eb8bu}, {" no major", 0, 0xe436eb84u},
    };
    static const GUID none;
    DWORD i;
    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        MEDIA type = source.type;
        if (KINDS[i].major == 0) { type.major = none; }
        if (KINDS[i].sub == 0) { type.sub = none; } else { type.sub.data1 = KINDS[i].sub; }
        res(KINDS[i].name, CALL2(pin, 11, &type));
    }
}
/* 数え上げるもの (IEnumMediaTypes) の、数・飛ばし・写し。 */
static void walks(void *pin) {
    void *types = NULL, *copy = NULL;
    MEDIA *many[8];
    DWORD got = 0x55, i;
    res("EnumMediaTypes", CALL2(pin, 12, &types));
    if (types == NULL) { return; }
    memset(many, 0, sizeof many);
    res(" Next 8", CALL4(types, 3, 8, many, &got)); f(MAIN, "got", got); end(MAIN);
    for (i = 0; i < 8; i++) {
        if (many[i] != NULL) { CoTaskMemFree(many[i]); }
    }
    res(" Reset", CALL1(types, 5));
    res(" Skip 1", CALL2(types, 4, 1));
    res(" Clone", CALL2(types, 6, &copy));
    if (copy != NULL) {
        many[0] = NULL;
        res(" copy Next 1", CALL4(copy, 3, 1, many, &got)); f(MAIN, "got", got); if (many[0] != NULL) { t(MAIN, " "); media(MAIN, many[0]); CoTaskMemFree(many[0]); } end(MAIN);
        res(" copy Release", (HRESULT)RELEASE(copy));
    }
    res(" Skip 100", CALL2(types, 4, 100));
    res(" Release", (HRESULT)RELEASE(types));
}
static void before(void *pin) {
    if (pin == (void *)&video.face[PIN]) { return; }
    say("---- before");
    peer_facts("splitter", pin, &source.face[PIN], &source.type);
    accepts(pin);
    walks(pin);
}

void entry(void) {
    HANDLE resource = FindResourceA(NULL, (LPCSTR)1, (LPCSTR)10);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    InitializeCriticalSection(&guard);
    movie = LockResource(LoadResource(NULL, resource));
    movie_size = SizeofResource(NULL, resource);
    CoInitialize(NULL);
    prepare(&source, "source", SOURCE);
    prepare(&video, "video", VIDEO);
    video.accepts = rgb;
    only_accepted = TRUE;
    /* グラフは、自分の描き手のピンにも先につなごうとする。 */
    offered = before;
    muted = TRUE;
    open_graph();
    CALL3(graph, 3, &video.face[FILTER], L"Pictures");
    CALL3(graph, 3, &source.face[FILTER], NULL);
    muted = FALSE;
    res("Render", CALL2(graph, 12, &source.face[PIN]));
    say("---- after");
    peer_facts("splitter", source.peer, &source.face[PIN], &source.type);
    accepts(source.peer);
    walks(source.peer);
    muted = TRUE;
    close_graph();
    retire(&video);
    retire(&source);
    CoUninitialize();
    muted = FALSE;
    flush_all();
    ExitProcess(42);
}
