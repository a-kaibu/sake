/*
 * フィルタグラフの知らせ (IMediaEventEx) と、フィルタが知らせを入れる口 (IMediaEventSink)。
 *
 * 知らせは順に並び、GetEvent が一つずつ取る。並べるたびに、頼まれたウィンドウへ頼まれたメッセージを一つ投函する。
 * EC_COMPLETE は、描き手の全てが終わりを告げたときに一つだけ並べる。
 */

#define EC_COMPLETE 1
#define EC_STREAM_ERROR_STILLPLAYING 7
#define EC_CLOCK_CHANGED 0x0D
#define EC_PAUSED 0x0E
#define EC_WINDOW_DESTROYED 0x15

typedef struct NOTICE {
    struct NOTICE *next;
    LONG code, first, second;
} NOTICE;

/* 知らせを並べて、ウィンドウへ伝える。 */
static void announce(GRAPH *graph, LONG code, LONG first, LONG second) {
    NOTICE *notice = take(sizeof *notice), **last;
    if (notice == NULL) { return; }
    notice->code = code;
    notice->first = first;
    notice->second = second;
    EnterCriticalSection(&graph->notice_lock);
    for (last = &graph->notices; *last != NULL; last = &(*last)->next) { }
    *last = notice;
    if (graph->window != NULL) { PostMessageA(graph->window, graph->message, 0, graph->message_data); }
    SetEvent(graph->noticed);
    LeaveCriticalSection(&graph->notice_lock);
}

/* 並んでいる知らせを捨てる。 */
static void forget_notices(GRAPH *graph) {
    while (graph->notices != NULL) {
        NOTICE *notice = graph->notices;
        graph->notices = notice->next;
        give(notice);
    }
}

/* 描き手の一つが終わりを告げた。全ての描き手が告げたら、告げた描き手を書かない EC_COMPLETE を並べる。 */
static void renderer_done(GRAPH *graph) {
    BOOL all;
    EnterCriticalSection(&graph->notice_lock);
    graph->done++;
    all = graph->done == graph->renderers;
    if (all) { graph->completed = TRUE; }
    LeaveCriticalSection(&graph->notice_lock);
    if (all) { announce(graph, EC_COMPLETE, S_OK, 0); }
}

/* 音楽を鳴らすグラフか (知らせは互換層の列にある)。 */
static BOOL sings(GRAPH *graph) { return graph->filters == NULL && graph->song[SONG_BUILDER] != NULL; }

static HRESULT WINAPI event_get(void *self, LONG *code, LONG *first, LONG *second, LONG timeout) {
    GRAPH *graph = GRAPH_OF(self);
    DWORD from = GetTickCount();
    for (;;) {
        NOTICE *notice;
        DWORD left = (DWORD)timeout;
        if (left != INFINITE) {
            DWORD passed = GetTickCount() - from;
            left = passed >= left ? 0 : left - passed;
        }
        if (sings(graph)) {
            void *event = graph->song[SONG_EVENT];
            return ((HRESULT(WINAPI *)(void *, LONG *, LONG *, LONG *, DWORD))SLOT(event, 8))(event, code, first, second, left);
        }
        EnterCriticalSection(&graph->notice_lock);
        notice = graph->notices;
        if (notice != NULL) { graph->notices = notice->next; }
        if (graph->notices == NULL) { ResetEvent(graph->noticed); }
        LeaveCriticalSection(&graph->notice_lock);
        if (notice != NULL) {
            *code = notice->code;
            *first = notice->first;
            *second = notice->second;
            give(notice);
            return S_OK;
        }
        if (WaitForSingleObject(graph->noticed, left) != 0) {
            *code = 0;
            *first = 0;
            *second = 0;
            return E_ABORT;
        }
    }
}
static HRESULT WINAPI event_handle(void *self, HANDLE *out) {
    GRAPH *graph = GRAPH_OF(self);
    if (graph->filters != NULL) { CrtUnsupported("IMediaEventEx", "測っていない方法か使い方"); }
    *out = graph->noticed;
    return S_OK;
}
static HRESULT WINAPI event_set_flags(void *self, DWORD flags) {
    GRAPH *graph = GRAPH_OF(self);
    if (graph->filters != NULL) { CrtUnsupported("IMediaEventEx", "測っていない方法か使い方"); }
    if ((flags & ~1u) != 0) { return E_INVALIDARG; }
    if (graph->song[SONG_BUILDER] != NULL) { SET_FLAGS(graph->song[SONG_EVENT], flags); }
    graph->notify_flags = flags;
    return S_OK;
}
static HRESULT WINAPI event_get_flags(void *self, DWORD *flags) {
    GRAPH *graph = GRAPH_OF(self);
    if (graph->filters != NULL) { CrtUnsupported("IMediaEventEx", "測っていない方法か使い方"); }
    *flags = graph->notify_flags;
    return S_OK;
}
static HRESULT WINAPI event_free(void *self, LONG code, LONG first, LONG second) {
    (void)self; (void)code; (void)first; (void)second;
    return S_OK;
}
static HRESULT WINAPI event_window(void *self, HWND window, LONG message, LONG data) {
    GRAPH *graph = GRAPH_OF(self);
    EnterCriticalSection(&graph->notice_lock);
    graph->window = window;
    graph->message = (UINT)message;
    graph->message_data = data;
    LeaveCriticalSection(&graph->notice_lock);
    if (sings(graph)) { return SET_WINDOW(graph->song[SONG_EVENT], window, message, data); }
    return S_OK;
}
static HRESULT WINAPI event_wait(void *self, LONG timeout, LONG *code) {
    GRAPH *graph = GRAPH_OF(self);
    if (graph->filters != NULL) { CrtUnsupported("IMediaEventEx", "測っていない方法か使い方"); }
    return ((HRESULT(WINAPI *)(void *, LONG, LONG *))SLOT(song_face(graph, SONG_EVENT), 9))(song_face(graph, SONG_EVENT), timeout, code);
}
static HRESULT WINAPI event_absent(void) {
    CrtUnsupported("IMediaEventEx", "測っていない方法か使い方");
    return E_NOTIMPL;
}
static void *const EVENT_TABLE[] = {
    (void *)graph_query, (void *)graph_add, (void *)graph_release,
    (void *)event_absent, (void *)event_absent, (void *)event_absent, (void *)event_absent, /* IDispatch */
    (void *)event_handle, (void *)event_get, (void *)event_wait, (void *)event_absent, (void *)event_absent,
    (void *)event_free, (void *)event_window, (void *)event_set_flags, (void *)event_get_flags,
};

/* フィルタの知らせ。描き手の窓の終わり (EC_WINDOW_DESTROYED) はグラフの中で受け、並べもせず窓へも伝えない。 */
static HRESULT WINAPI sink_notify(void *self, LONG code, LONG first, LONG second) {
    (void)second;
    switch (code) {
    case EC_COMPLETE:
        renderer_done(GRAPH_OF(self));
        return S_OK;
    case EC_WINDOW_DESTROYED:
        /* Windows は渡されたフィルタを確かめずに読んで落ちる。 */
        if (first == 0) { CrtUnsupported("IMediaEventSink::Notify", "測っていない知らせか、フィルタの NULL"); }
        return S_OK;
    default:
        CrtUnsupported("IMediaEventSink::Notify", "測っていない知らせか、フィルタの NULL");
        return E_NOTIMPL;
    }
}
static void *const SINK_TABLE[] = {(void *)graph_query, (void *)graph_add, (void *)graph_release, (void *)sink_notify};
