/*
 * フィルタグラフのオブジェクト: 面の照会、参照の数、フィルタを足すこと、ピンから先をつなぐこと (IGraphBuilder)。
 */

/* IID に答える面。`FACES` なら E_NOINTERFACE。 */
static FACE_KIND face_of(const GUID *iid) {
    static const struct { const GUID *iid; FACE_KIND face; } ANSWERS[] = {
        {&IID_IUnknown, FACE_UNKNOWN}, {&IID_IFilterGraph, FACE_BUILDER}, {&IID_IGraphBuilder, FACE_BUILDER},
        {&IID_IMediaControl, FACE_CONTROL}, {&IID_IMediaEvent, FACE_EVENT}, {&IID_IMediaEventEx, FACE_EVENT},
        {&IID_IMediaSeeking, FACE_SEEKING}, {&IID_IBasicAudio, FACE_AUDIO}, {&IID_IMediaFilter, FACE_FILTER},
        {&IID_IMediaEventSink, FACE_SINK}, {&IID_IDispatch, FACES}, {&IID_IDirectSound, FACES},
    };
    DWORD i;
    for (i = 0; i < sizeof ANSWERS / sizeof ANSWERS[0]; i++) {
        if (same(iid, ANSWERS[i].iid)) { return ANSWERS[i].face; }
    }
    CrtUnsupported("IFilterGraph::QueryInterface", "フィルタグラフが答えるか測っていない IID");
    return FACES;
}

static HRESULT WINAPI graph_query(void *self, const GUID *iid, void **out) {
    GRAPH *graph = GRAPH_OF(self);
    FACE_KIND face;
    if (iid == NULL || out == NULL) { CrtUnsupported("IFilterGraph::QueryInterface", "照会の出力先か IID が NULL"); }
    face = face_of(iid);
    *out = NULL;
    if (face == FACES) { return E_NOINTERFACE; }
    InterlockedIncrement(&graph->refs);
    *out = &graph->face[face];
    return S_OK;
}
static DWORD WINAPI graph_add(void *self) { return (DWORD)InterlockedIncrement(&GRAPH_OF(self)->refs); }

/* 音楽のグラフの面 `kind`。初めて要るときに互換層から作る。 */
static void *song_face(GRAPH *graph, SONG_KIND kind) {
    if (graph->song[SONG_BUILDER] == NULL) {
        void *builder = MusicGraphOn(graph->noticed);
        QUERY(builder, &IID_IMediaControl, &graph->song[SONG_CONTROL]);
        QUERY(builder, &IID_IMediaEvent, &graph->song[SONG_EVENT]);
        QUERY(builder, &IID_IBasicAudio, &graph->song[SONG_AUDIO]);
        graph->song[SONG_BUILDER] = builder;
        if (graph->notify_flags != 0) { SET_FLAGS(graph->song[SONG_EVENT], graph->notify_flags); }
        if (graph->window != NULL) { SET_WINDOW(graph->song[SONG_EVENT], graph->window, (LONG)graph->message, graph->message_data); }
    }
    return graph->song[kind];
}

/* 次に外すフィルタ: 一度でも流れを用意したグラフは描き手から、他は足した新しい順。 */
static MEMBER *take_member(GRAPH *graph) {
    MEMBER **at = &graph->filters, *member;
    if (graph->sorted) {
        while (*at != NULL && !renders((*at)->filter)) { at = &(*at)->next; }
        if (*at == NULL) { at = &graph->filters; }
    }
    member = *at;
    if (member != NULL) { *at = member->next; }
    return member;
}
/* 足されたフィルタの全てか、描き手だけを、つなぎ・時計・グラフの順に外して放す。 */
static void drop_members(GRAPH *graph, BOOL renderers) {
    MEMBER *member;
    while (graph->filters != NULL) {
        if (renderers) {
            for (member = graph->filters; member != NULL && !renders(member->filter); member = member->next) { }
            if (member == NULL) { return; }
        }
        member = take_member(graph);
        unplug(member->filter);
        FILTER_CLOCK(member->filter, NULL);
        FILTER_JOIN(member->filter, NULL, NULL);
        RELEASE(member->filter);
        give(member);
    }
}
/*
 * 参照の無くなったグラフを片づける: 止め、フィルタを一つずつ外す。動画の部品は Render がつないだときに足した一番新しいフィルタなので、
 * 並べ替えていないグラフでは初めに、描き手から並べたグラフでは描き手の次に外れる。
 */
static void destroy(GRAPH *graph) {
    int i;
    halt(graph, FALSE);
    /* グラフが自分で選んだ時計だけを、初めに全てのフィルタから外す。 */
    if (graph->own_clock) { set_clock(graph, NULL); }
    if (graph->sorted) { drop_members(graph, TRUE); }
    if (graph->movie != NULL) { close_movie(graph->movie); }
    drop_members(graph, FALSE);
    if (graph->clock != NULL) { RELEASE(graph->clock); }
    for (i = 0; i < SONG_FACES; i++) {
        if (graph->song[i] != NULL) { RELEASE(graph->song[i]); }
    }
    forget_notices(graph);
    CloseHandle(graph->noticed);
    CloseHandle(graph->cancelled);
    DeleteCriticalSection(&graph->notice_lock);
    DeleteCriticalSection(&graph->lock);
    give(graph);
}
static DWORD WINAPI graph_release(void *self) {
    GRAPH *graph = GRAPH_OF(self);
    LONG left = InterlockedDecrement(&graph->refs);
    if (left != 0) { return (DWORD)left; }
    /* 片づけの間にフィルタが数を増やして戻しても、二度は片づけない。 */
    graph->refs = 1;
    destroy(graph);
    SetLastError(0);
    return 0;
}

/* ピンがつながっていれば、相手と自分のつなぎを外す。 */
static void unplug_pin(void *pin) {
    void *peer = NULL;
    if (PIN_CONNECTED(pin, &peer) < 0 || peer == NULL) { return; }
    PIN_DISCONNECT(peer);
    PIN_DISCONNECT(pin);
    RELEASE(peer);
}
/* フィルタのピンを全て外す。 */
static void unplug(void *filter) {
    void *walk = NULL, *pin = NULL;
    if (FILTER_PINS(filter, &walk) < 0) { return; }
    while (PINS_NEXT(walk, &pin) == S_OK) {
        unplug_pin(pin);
        RELEASE(pin);
    }
    RELEASE(walk);
}

/* 4 桁の番号の名前。 */
static void number_name(WCHAR name[5], DWORD number) {
    int i;
    for (i = 3; i >= 0; i--) {
        name[i] = (WCHAR)('0' + number % 10);
        number /= 10;
    }
    name[4] = 0;
}
static HRESULT WINAPI builder_add(void *self, void *filter, const WCHAR *name) {
    GRAPH *graph = GRAPH_OF(self);
    MEMBER *member;
    WCHAR numbered[5];
    HRESULT hr;
    if (filter == NULL) { return E_POINTER; }
    if (graph->song[SONG_BUILDER] != NULL) { CrtUnsupported("IFilterGraph::AddFilter", "音楽を鳴らすグラフへ足すフィルタ"); }
    if (graph->notify_flags != 0) { CrtUnsupported("IFilterGraph::AddFilter", "通知を止めたグラフへ足すフィルタ"); }
    EnterCriticalSection(&graph->lock);
    if (graph->state != STOPPED || graph->sorted) { CrtUnsupported("IFilterGraph::AddFilter", "止まっていないか、一度流したグラフへ足すフィルタ"); }
    if (name == NULL) {
        graph->named++;
        number_name(numbered, graph->named);
        name = numbered;
    }
    member = take(sizeof *member);
    if (member == NULL) { LeaveCriticalSection(&graph->lock); return E_OUTOFMEMORY; }
    ADDREF(filter);
    member->filter = filter;
    hr = FILTER_JOIN(filter, &graph->face[FACE_BUILDER], name);
    if (hr < 0) {
        RELEASE(filter);
        give(member);
    } else {
        member->next = graph->filters;
        graph->filters = member;
        if (graph->clock != NULL) { FILTER_CLOCK(filter, graph->clock); }
    }
    LeaveCriticalSection(&graph->lock);
    return hr;
}

/* 出口のピン `out` の持ち主の次につなげる、まだつないでいない入口のピンを、足した新しい順に `visit` へ渡す。TRUE で終える。 */
static BOOL each_open_input(GRAPH *graph, BOOL (*visit)(void *context, void *pin), void *context) {
    MEMBER *member;
    BOOL found = FALSE;
    for (member = graph->filters; member != NULL && !found; member = member->next) {
        void *walk = NULL, *pin = NULL;
        if (FILTER_PINS(member->filter, &walk) < 0) { continue; }
        while (!found && PINS_NEXT(walk, &pin) == S_OK) {
            DWORD way = 1;
            void *to = NULL;
            PIN_DIRECTION(pin, &way);
            if (PIN_CONNECTED(pin, &to) >= 0 && to != NULL) { RELEASE(to); } else if (way == 0) { found = visit(context, pin); }
            RELEASE(pin);
        }
        RELEASE(walk);
    }
    return found;
}
static BOOL connect_source(void *out, void *in) { return PIN_CONNECT(out, in, NULL) >= 0; }

static HRESULT WINAPI builder_render(void *self, void *out) {
    GRAPH *graph = GRAPH_OF(self);
    HRESULT hr;
    if (out == NULL) { return E_POINTER; }
    EnterCriticalSection(&graph->lock);
    if (graph->movie != NULL || graph->state != STOPPED) { CrtUnsupported("IGraphBuilder::Render", "動画を既につないだグラフの Render"); }
    if (each_open_input(graph, connect_source, out)) {
        graph->renderers = 1;
        hr = S_OK;
    } else {
        graph->movie = open_movie(graph);
        if (graph->movie == NULL) { LeaveCriticalSection(&graph->lock); return E_OUTOFMEMORY; }
        if (PIN_CONNECT(out, movie_input(graph->movie), NULL) < 0) { CrtUnsupported("IGraphBuilder::Render", "MPEG-1 のシステムストリームでない源"); }
        hr = render_movie(graph->movie);
    }
    LeaveCriticalSection(&graph->lock);
    return hr;
}
#define RENDER_FILE(builder, name, list) (((HRESULT(WINAPI *)(void *, const WCHAR *, const WCHAR *))SLOT(builder, 13))(builder, name, list))
static HRESULT WINAPI builder_render_file(void *self, const WCHAR *name, const WCHAR *list) {
    GRAPH *graph = GRAPH_OF(self);
    void *trial;
    HRESULT hr;
    DWORD error;
    if (graph->filters == NULL) { return RENDER_FILE(song_face(graph, SONG_BUILDER), name, list); }
    /* フィルタを足したグラフでは、開けないファイルの答えだけを測ってある (BGI.exe が無いファイルの名前を渡す)。 */
    trial = MusicGraphOn(graph->noticed);
    hr = RENDER_FILE(trial, name, list);
    if (hr >= 0) { CrtUnsupported("IGraphBuilder::RenderFile", "フィルタを足したグラフの RenderFile"); }
    error = GetLastError();
    RELEASE(trial);
    SetLastError(error);
    return hr;
}
static HRESULT WINAPI builder_default_clock(void *self) {
    GRAPH *graph = GRAPH_OF(self);
    EnterCriticalSection(&graph->lock);
    choose_clock(graph);
    LeaveCriticalSection(&graph->lock);
    return S_OK;
}
static HRESULT WINAPI builder_absent(void) {
    CrtUnsupported("IGraphBuilder", "測っていない方法");
    return E_NOTIMPL;
}
/* 並びは strmif.h の宣言の順。 */
static void *const BUILDER_TABLE[] = {
    (void *)graph_query, (void *)graph_add, (void *)graph_release,
    (void *)builder_add, (void *)builder_absent, (void *)builder_absent, (void *)builder_absent, (void *)builder_absent, (void *)builder_absent, (void *)builder_absent,
    (void *)builder_default_clock,
    (void *)builder_absent, (void *)builder_render, (void *)builder_render_file, (void *)builder_absent, (void *)builder_absent, (void *)builder_absent, (void *)builder_absent,
};
static void *const UNKNOWN_TABLE[] = {(void *)graph_query, (void *)graph_add, (void *)graph_release};

/* 新しいグラフの、`iid` の面を `*out` に書く。 */
static HRESULT make_graph(const GUID *iid, void **out) {
    static void *const *const TABLES[FACES] = {BUILDER_TABLE, CONTROL_TABLE, EVENT_TABLE, SEEKING_TABLE, AUDIO_TABLE, FILTER_TABLE, SINK_TABLE, UNKNOWN_TABLE};
    FACE_KIND face = face_of(iid);
    GRAPH *graph;
    int i;
    *out = NULL;
    if (face == FACES) { return E_NOINTERFACE; }
    graph = take(sizeof *graph);
    if (graph == NULL) { return E_OUTOFMEMORY; }
    for (i = 0; i < FACES; i++) {
        graph->face[i].table = TABLES[i];
        graph->face[i].graph = graph;
    }
    graph->refs = 1;
    graph->noticed = CreateEventA(NULL, TRUE, FALSE, NULL);
    graph->cancelled = CreateEventA(NULL, TRUE, FALSE, NULL);
    InitializeCriticalSection(&graph->lock);
    InitializeCriticalSection(&graph->notice_lock);
    *out = &graph->face[face];
    return S_OK;
}
