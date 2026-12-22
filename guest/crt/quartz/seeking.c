/*
 * 位置と長さ (IMediaSeeking) の、グラフの面。全ての描き手の IMediaSeeking を引いて答えを合わせる。
 */

/* 全ての描き手に IMediaSeeking を引き、`visit` を呼ぶ。一つでも持たないか断れば、その答えで終える。 */
static HRESULT each_renderer(GRAPH *graph, HRESULT (*visit)(void *context, void *seeking), void *context) {
    MEMBER *member;
    HRESULT hr = E_NOTIMPL;
    for (member = graph->filters; member != NULL; member = member->next) {
        void *seeking = NULL;
        if (!renders(member->filter)) { continue; }
        if (QUERY(member->filter, &IID_IMediaSeeking, &seeking) < 0) { return E_NOTIMPL; }
        hr = visit(context, seeking);
        RELEASE(seeking);
        if (hr < 0) { return hr; }
    }
    return hr;
}
static HRESULT ask_stop(void *context, void *seeking) { return SEEK_TIME(seeking, 11, context); }
static HRESULT ask_length(void *context, void *seeking) { return SEEK_TIME(seeking, 10, context); }
static HRESULT ask_caps(void *context, void *seeking) {
    DWORD caps = 0;
    HRESULT hr = SEEK(seeking, 3, (void *, DWORD *), &caps);
    *(DWORD *)context &= caps;
    return hr;
}

/* 流れの位置: 終わりまで流れていれば長さ、他は流れの時刻。 */
static TIME position(GRAPH *graph) {
    TIME now;
    EnterCriticalSection(&graph->lock);
    now = graph->completed && graph->movie != NULL ? graph->movie->facts.length : stream_time(graph);
    LeaveCriticalSection(&graph->lock);
    return now;
}

static HRESULT WINAPI seeking_caps(void *self, DWORD *caps) {
    *caps = 0xFFFFFFFFu;
    return each_renderer(GRAPH_OF(self), ask_caps, caps);
}
static HRESULT WINAPI seeking_supports(void *self, const GUID *format) { (void)self; return same(format, &TIME_FORMAT_MEDIA_TIME) ? S_OK : S_FALSE; }
static HRESULT WINAPI seeking_format(void *self, GUID *format) { (void)self; *format = TIME_FORMAT_MEDIA_TIME; return S_OK; }
static HRESULT WINAPI seeking_length(void *self, TIME *out) { return each_renderer(GRAPH_OF(self), ask_length, out); }
static HRESULT WINAPI seeking_stop(void *self, TIME *out) { return each_renderer(GRAPH_OF(self), ask_stop, out); }
static HRESULT WINAPI seeking_now(void *self, TIME *out) { *out = position(GRAPH_OF(self)); return S_OK; }
static HRESULT WINAPI seeking_convert(void *self, TIME *to, const GUID *into, TIME from, const GUID *given) {
    (void)self;
    if ((into != NULL && !same(into, &TIME_FORMAT_MEDIA_TIME)) || (given != NULL && !same(given, &TIME_FORMAT_MEDIA_TIME))) { CrtUnsupported("IMediaSeeking", "測っていない方法"); }
    *to = from;
    return S_OK;
}
static HRESULT WINAPI seeking_positions(void *self, TIME *now, TIME *stop) {
    if (now != NULL) { *now = position(GRAPH_OF(self)); }
    if (stop == NULL) { return S_OK; }
    *stop = 0;
    return each_renderer(GRAPH_OF(self), ask_stop, stop);
}
static HRESULT WINAPI seeking_available(void *self, TIME *from, TIME *to) {
    if (from != NULL) { *from = 0; }
    return to == NULL ? S_OK : each_renderer(GRAPH_OF(self), ask_length, to);
}
static HRESULT WINAPI seeking_set_rate(void *self, double rate) {
    (void)self;
    if (rate != 1.0) { CrtUnsupported("IMediaSeeking", "1 倍でない速さ"); }
    return S_OK;
}
static HRESULT WINAPI seeking_rate(void *self, double *rate) { (void)self; *rate = 1.0; return S_OK; }
/* 流れの初めへ戻す。流れていれば一時停止にして流し直し、走っていたなら用意の後でまた走らせる。 */
static HRESULT WINAPI seeking_set(void *self, TIME *now, DWORD how, TIME *stop, DWORD until) {
    GRAPH *graph = GRAPH_OF(self);
    TIME end = 0;
    HRESULT hr;
    if (how != AM_SEEKING_ABSOLUTE || now == NULL || *now != 0 || until != AM_SEEKING_NO_POSITIONING) { CrtUnsupported("IMediaSeeking", "流れの初めでない位置へ移すこと"); }
    (void)stop;
    hr = each_renderer(graph, ask_stop, &end);
    if (hr < 0) { return hr; }
    return rewind_graph(graph);
}
static HRESULT WINAPI seeking_absent(void) {
    CrtUnsupported("IMediaSeeking", "測っていない方法");
    return E_NOTIMPL;
}
static void *const SEEKING_TABLE[] = {
    (void *)graph_query, (void *)graph_add, (void *)graph_release, (void *)seeking_caps, (void *)seeking_absent, (void *)seeking_supports, (void *)seeking_format,
    (void *)seeking_format, (void *)seeking_supports, (void *)seeking_absent, (void *)seeking_length, (void *)seeking_stop, (void *)seeking_now, (void *)seeking_convert,
    (void *)seeking_set, (void *)seeking_positions, (void *)seeking_available, (void *)seeking_set_rate, (void *)seeking_rate, (void *)seeking_absent,
};
