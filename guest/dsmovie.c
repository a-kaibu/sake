/*
 * DirectShow のグラフで、メモリの中の MPEG-1 の動画を自分の描き手へ流す縦の測定 (体験版 47d8 の BGI.exe の作り)。
 * 描き手は RGB24 と RGB32 の VIDEOINFO だけを受け、時計を待って見せる。グラフが描き手と源をつなぐ順、渡す型、入れ物、標本、知らせ、
 * 位置、やり直し、解放の順を書く。画素はハッシュで、時計の時刻は書かない。
 */
#include "dsscene.h"

static PART source, video;

static BOOL rgb(const MEDIA *type) {
    return same(&type->major, &TYPE_VIDEO) && (same(&type->sub, &SUB_RGB24) || same(&type->sub, &SUB_RGB32)) && same(&type->format, &FORMAT_VIDEO);
}

/* 描き手がつないだ相手 (復号器の出口のピン) へ尋ねられること。 */
static void peer_facts(void) {
    void *peer = video.peer, *filter = NULL, *to = NULL, *types = NULL, *quality = NULL, *input = NULL;
    MEDIA *type = NULL;
    MEDIA connected;
    DWORD info[70], way = 9, got = 0;
    WCH *id = NULL;
    BYTE label[260];
    GUID clsid;
    if (peer == NULL) { say("no peer"); return; }
    res("peer.QueryPinInfo", CALL2(peer, 8, info));
    filter = *(void **)info;
    t(MAIN, " name="); wide(MAIN, (WCH *)&info[2]); f(MAIN, "dir", info[1]); end(MAIN);
    res("peer.QueryDirection", CALL2(peer, 9, &way)); f(MAIN, "dir", way); end(MAIN);
    res("peer.QueryId", CALL2(peer, 10, &id));
    if (id != NULL) { t(MAIN, " id="); wide(MAIN, id); end(MAIN); CoTaskMemFree(id); }
    res("peer.ConnectedTo", CALL2(peer, 6, &to)); f(MAIN, "me", to == (void *)&video.face[PIN]); end(MAIN);
    if (to != NULL) { RELEASE(to); }
    res("peer.ConnectionMediaType", CALL2(peer, 7, &connected)); media(MAIN, &connected); end(MAIN);
    CoTaskMemFree(connected.data);
    res("peer.QueryAccept", CALL2(peer, 11, &video.type));
    res("peer.EnumMediaTypes", CALL2(peer, 12, &types));
    while (types != NULL && CALL4(types, 3, 1, &type, &got) == S_OK) { media(MAIN, type); end(MAIN); CoTaskMemFree(type->data); CoTaskMemFree(type); }
    if (types != NULL) { RELEASE(types); }
    res("peer IQualityControl", CALL3(peer, 0, &IID_QUALITY, &quality));
    if (quality != NULL) { RELEASE(quality); }
    res("peer IMemInputPin", CALL3(peer, 0, &IID_MEM_INPUT, &input));
    if (input != NULL) { RELEASE(input); }
    if (filter != NULL) {
        res("peer filter", CALL2(filter, 12, label)); t(MAIN, " name="); wide(MAIN, (WCH *)label); f(MAIN, "graph", *(void **)(label + 256) != NULL); end(MAIN);
        if (*(void **)(label + 256) != NULL) { RELEASE(*(void **)(label + 256)); }
        res("peer filter class", CALL2(filter, 3, &clsid)); g(MAIN, &clsid); end(MAIN);
        RELEASE(filter);
    }
}
/* 標本の印と、描き手が遅れを告げたときの答え。 */
static void picture(PART *part, void *sample, TIME from) {
    DWORD props[12] = {48}, i;
    TIME to = 0, whole = 0;
    void *two = NULL, *type = NULL, *quality = NULL;
    HRESULT hr = CALL3(sample, 5, &whole, &to);
    CHANNEL c = part->channel;
    f(c, "hr", (DWORD)hr); f64(c, "from", from); f64(c, "to", to); f(c, "bytes", (DWORD)CALL1(sample, 11)); f(c, "hash", part->hash);
    f(c, "sync", (DWORD)CALL1(sample, 7)); f(c, "preroll", (DWORD)CALL1(sample, 9)); f(c, "gap", (DWORD)CALL1(sample, 15)); f(c, "type", (DWORD)CALL2(sample, 13, &type));
    f(c, "media", (DWORD)CALL3(sample, 17, &whole, &to));
    if (part->count < 3) {
        hr = CALL3(sample, 0, &IID_SAMPLE2, &two);
        f(c, "two", (DWORD)hr);
        if (two != NULL) {
            f(c, "props", (DWORD)CALL3(two, 19, 48, props));
            for (i = 0; i < 12; i++) { t(c, ","); x(c, i == 9 || i == 10 ? props[i] != 0 : props[i]); }
            RELEASE(two);
        }
    }
    end(c);
    part->hash = 0x811c9dc5u;
    if (part->count == 5 && CALL3(part->peer, 0, &IID_QUALITY, &quality) == S_OK) {
        t(c, " Notify"); f(c, "hr", (DWORD)((HRESULT(WINAPI *)(void *, void *, DWORD, LONG, TIME, TIME))SLOT(quality, 3))(quality, &part->face[FILTER], 0, 1000, 0, from)); end(c);
        RELEASE(quality);
    }
}
static void seeking_facts(void) {
    TIME v = -1, w = -1;
    double rate = 0.0;
    DWORD caps = 0;
    GUID format;
    HRESULT hr;
    hr = CALL2(seeking, 3, &caps); t(MAIN, "GetCapabilities"); f(MAIN, "hr", (DWORD)hr); f(MAIN, "caps", caps); end(MAIN);
    res("IsFormatSupported", CALL2(seeking, 5, &TIME_FORMAT));
    hr = CALL2(seeking, 7, &format); t(MAIN, "GetTimeFormat"); f(MAIN, "hr", (DWORD)hr); t(MAIN, " "); g(MAIN, &format); end(MAIN);
    res("IsUsingTimeFormat", CALL2(seeking, 8, &TIME_FORMAT));
    hr = ((HRESULT(WINAPI *)(void *, TIME *, const GUID *, TIME, const GUID *))SLOT(seeking, 13))(seeking, &v, &TIME_FORMAT, 1234567, &format);
    t(MAIN, "ConvertTimeFormat"); f(MAIN, "hr", (DWORD)hr); f64(MAIN, "to", v); end(MAIN);
    hr = CALL2(seeking, 10, &v); t(MAIN, "GetDuration"); f(MAIN, "hr", (DWORD)hr); f64(MAIN, "to", v); end(MAIN);
    hr = CALL2(seeking, 11, &v); t(MAIN, "GetStopPosition"); f(MAIN, "hr", (DWORD)hr); f64(MAIN, "to", v); end(MAIN);
    hr = CALL2(seeking, 12, &v); t(MAIN, "GetCurrentPosition"); f(MAIN, "hr", (DWORD)hr); f64(MAIN, "to", v); end(MAIN);
    hr = CALL3(seeking, 16, &v, &w); t(MAIN, "GetAvailable"); f(MAIN, "hr", (DWORD)hr); f64(MAIN, "from", v); f64(MAIN, "to", w); end(MAIN);
    hr = CALL2(seeking, 18, &rate); t(MAIN, "GetRate"); f(MAIN, "hr", (DWORD)hr); f(MAIN, "high", ((DWORD *)&rate)[1]); end(MAIN);
}
static void volume(LONG value) {
    LONG got = 0x55555555;
    HRESULT hr = CALL2(audio, 7, value);
    t(MAIN, "put_Volume"); f(MAIN, "value", (DWORD)value); f(MAIN, "hr", (DWORD)hr);
    hr = CALL2(audio, 8, &got); f(MAIN, "get", (DWORD)hr); f(MAIN, "got", (DWORD)got); end(MAIN);
}
static void missing(const WCH *name) {
    HRESULT hr;
    SetLastError(1234);
    hr = CALL3(graph, 13, name, NULL);
    t(MAIN, "RenderFile missing"); f(MAIN, "hr", (DWORD)hr); f(MAIN, "error", GetLastError()); end(MAIN);
}
/* 走っている間の位置は時計で変わるので、頭と終わりの間かだけを見る。 */
static void running_position(void) {
    TIME now = -1, stop = -1;
    DWORD from = GetTickCount();
    while (GetTickCount() - from < 500) { pump(); }
    CALL3(seeking, 15, &now, &stop);
    t(MAIN, "running"); f(MAIN, "after_start", now > 0); f(MAIN, "before_stop", now < stop); end(MAIN);
}

void entry(void) {
    HANDLE resource = FindResourceA(NULL, (LPCSTR)1, (LPCSTR)10);
    TIME zero = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    InitializeCriticalSection(&guard);
    movie = LockResource(LoadResource(NULL, resource));
    movie_size = SizeofResource(NULL, resource);
    hashed = TRUE;
    make_window();
    res("CoInitialize", CoInitialize(NULL));
    prepare(&source, "source", SOURCE);
    prepare(&video, "video", VIDEO);
    video.accepts = rgb;
    video.shown = picture;
    video.paced = TRUE;
    open_graph();
    res("AddFilter video", CALL3(graph, 3, &video.face[FILTER], L"Movie Renderer"));
    volume(0);
    /* BGI.exe は源を足す前に、無いファイルの名前 (拡張子なし) を RenderFile へ渡し、答えを見ない。 */
    missing(L"SakeMovieRenderer00000000");
    missing(L"SakeMovieRenderer00000000.mpg");
    res("AddFilter source", CALL3(graph, 3, &source.face[FILTER], NULL));
    res("Render", CALL2(graph, 12, &source.face[PIN]));
    peer_facts();
    seeking_facts();
    res("SetRate", ((HRESULT(WINAPI *)(void *, double))SLOT(seeking, 17))(seeking, 1.0));
    volume(0); volume(1); volume(-10001); volume(-600); volume(-10000);
    res("SetNotifyWindow", CALL4(event, 13, window, WM_GRAPH, 0x77));
    settle();
    flush_all();

    say("---- run");
    res("Run", CALL1(control, 7));
    settle();
    running_position();
    until_finished();
    settle();
    positions("ended");
    flush_all();

    say("---- again");
    finished = FALSE;
    res("SetPositions", CALL5(seeking, 14, &zero, 1, NULL, 0));
    positions("rewound");
    res("Run", CALL1(control, 7));
    settle();
    running_position();
    res("Pause", CALL1(control, 8));
    settle();
    res("Pause", CALL1(control, 8));
    res("Run", CALL1(control, 7));
    settle();
    res("Run", CALL1(control, 7));
    until_finished();
    positions("ended");
    flush_all();

    say("---- stop and release");
    res("Stop", CALL1(control, 9));
    settle();
    positions("stopped");
    res("Stop", CALL1(control, 9));
    pump();
    drain();
    close_graph();
    retire(&video);
    retire(&source);
    CoUninitialize();
    flush_all();
    ExitProcess(42);
}
