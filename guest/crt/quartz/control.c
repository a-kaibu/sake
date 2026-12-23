/*
 * フィルタグラフの再生 (IMediaControl と IMediaFilter)。
 *
 * どの切り替えも、描き手から源へ向かう順に伝える。止まっている所からの Run は、まず全てを一時停止にして標本を流し始め、描き手の
 * 全てが初めの標本を持ってから、別のスレッドが同じ時計の時刻を渡して Run を伝える。待つ間の GetState は VFW_S_STATE_INTERMEDIATE。
 */

#define VFW_S_STATE_INTERMEDIATE 0x40237

/* 足されたフィルタと動画の部品へ、描き手から源へ向かう順に頼むこと。 */
typedef enum { ORDER_STOP, ORDER_PAUSE, ORDER_RUN, ORDER_CLOCK } ORDER;

/* フィルタが入口のピンを持つか (描き手)。 */
static BOOL renders(void *filter) {
    void *walk = NULL, *pin = NULL;
    BOOL found = FALSE;
    if (FILTER_PINS(filter, &walk) < 0) { return FALSE; }
    while (!found && PINS_NEXT(walk, &pin) == S_OK) {
        DWORD way = 1;
        PIN_DIRECTION(pin, &way);
        found = way == 0;
        RELEASE(pin);
    }
    RELEASE(walk);
    return found;
}
static HRESULT tell(GRAPH *graph, void *filter, ORDER order) {
    switch (order) {
    case ORDER_STOP: return FILTER_STOP(filter);
    case ORDER_PAUSE: return FILTER_PAUSE(filter);
    case ORDER_RUN: return FILTER_RUN(filter, graph->start);
    case ORDER_CLOCK: return FILTER_CLOCK(filter, graph->clock);
    }
    return S_OK;
}
/* 一つでも S_FALSE (まだ済んでいない) なら S_FALSE。断るフィルタの答えはそのまま返す。 */
static HRESULT tell_all(GRAPH *graph, ORDER order) {
    HRESULT whole = S_OK, hr;
    int rank;
    for (rank = 0; rank < 2; rank++) {
        MEMBER *member;
        for (member = graph->filters; member != NULL; member = member->next) {
            if (renders(member->filter) != (rank == 0)) { continue; }
            hr = tell(graph, member->filter, order);
            if (hr < 0) { return hr; }
            if (hr == S_FALSE) { whole = S_FALSE; }
        }
        if (rank == 0 && graph->movie != NULL) {
            switch (order) {
            case ORDER_STOP: stop_movie(graph->movie); break;
            case ORDER_PAUSE: pause_movie(graph->movie); break;
            case ORDER_RUN: run_movie(graph->movie); break;
            case ORDER_CLOCK: break;
            }
        }
    }
    return whole;
}

/* 時計を `clock` (NULL は無し) に替え、全てのフィルタへ渡す。 */
static void set_clock(GRAPH *graph, void *clock) {
    if (clock != NULL) { ADDREF(clock); }
    if (graph->clock != NULL) { RELEASE(graph->clock); }
    graph->clock = clock;
    tell_all(graph, ORDER_CLOCK);
}
/* 既定の時計にする。 */
static void choose_clock(GRAPH *graph) {
    CLOCK *clock = make_clock();
    graph->clock_chosen = TRUE;
    if (clock == NULL) { return; }
    set_clock(graph, clock);
    clock_release(clock);
    announce(graph, EC_CLOCK_CHANGED, 0, 0);
}

static TIME clock_now(GRAPH *graph) {
    TIME now = 0;
    if (graph->clock != NULL) { ((HRESULT(WINAPI *)(void *, TIME *))SLOT(graph->clock, 3))(graph->clock, &now); }
    return now;
}

/* 描き手の全てが用意を終えたか。錠を持たずに呼ぶ。 */
static BOOL all_ready(GRAPH *graph) {
    MEMBER *member;
    BOOL ready = TRUE;
    EnterCriticalSection(&graph->lock);
    for (member = graph->filters; member != NULL && ready; member = member->next) {
        DWORD state = 0;
        ready = FILTER_STATE(member->filter, 0, &state) != VFW_S_STATE_INTERMEDIATE;
    }
    ready = ready && (graph->movie == NULL || movie_ready(graph->movie));
    LeaveCriticalSection(&graph->lock);
    return ready;
}
/* 描き手の全てが用意を終えるか、やめさせられるまで待つ。用意が済めば TRUE。錠を持たずに呼ぶ。 */
static BOOL wait_ready(GRAPH *graph) {
    while (!all_ready(graph)) {
        if (WaitForSingleObject(graph->cancelled, 10) == 0) { return FALSE; }
    }
    return TRUE;
}
/* 用意が済んでから、用意を終えた知らせを並べるまでのミリ秒。 */
#define NOTICE_DELAY 10u
/* 全てのフィルタを、流れの時刻 `reached` から走らせる。錠の中で呼ぶ。 */
static void roll(GRAPH *graph) {
    graph->start = clock_now(graph) - graph->reached;
    graph->rolling = TRUE;
    graph->ran = TRUE;
    tell_all(graph, ORDER_RUN);
}
static DWORD WINAPI starter_thread(void *parameter) {
    GRAPH *graph = parameter;
    if (!wait_ready(graph)) { return 0; }
    /* 一時停止だけなら、GetState は用意の済んだ時に答え、知らせはその後に届く。 */
    if (graph->state == PAUSED && WaitForSingleObject(graph->cancelled, NOTICE_DELAY) == 0) { return 0; }
    EnterCriticalSection(&graph->lock);
    if (WaitForSingleObject(graph->cancelled, 0) != 0) {
        announce(graph, EC_PAUSED, S_OK, 0);
        if (graph->state == RUNNING) { roll(graph); }
    }
    LeaveCriticalSection(&graph->lock);
    return 0;
}
/* starter をやめさせて終わりを待つ。錠を持たずに呼ぶ。 */
static void cancel_starter(GRAPH *graph) {
    HANDLE starter;
    EnterCriticalSection(&graph->lock);
    starter = graph->starter;
    graph->starter = NULL;
    LeaveCriticalSection(&graph->lock);
    if (starter == NULL) { return; }
    SetEvent(graph->cancelled);
    WaitForSingleObject(starter, INFINITE);
    CloseHandle(starter);
    ResetEvent(graph->cancelled);
}

/* 今の流れの時刻。 */
static TIME stream_time(GRAPH *graph) {
    if (graph->state == RUNNING && graph->rolling) { return clock_now(graph) - graph->start; }
    return graph->reached;
}

/* 止める。位置は、止めた所のまま残る。`gently` なら、走っている所からは一時停止を通す。 */
static void halt(GRAPH *graph, BOOL gently) {
    cancel_starter(graph);
    EnterCriticalSection(&graph->lock);
    if (graph->state != STOPPED) {
        graph->reached = stream_time(graph);
        if (gently && graph->state == RUNNING) { tell_all(graph, ORDER_PAUSE); }
        tell_all(graph, ORDER_STOP);
        graph->state = STOPPED;
        graph->rolling = FALSE;
        graph->ran = FALSE;
        if (graph->movie != NULL) { rewind_movie(graph->movie); }
    }
    LeaveCriticalSection(&graph->lock);
}

/* 流れの初めへ戻す。流れていれば流し直し、走っていたなら用意の後でまた走らせる。 */
static HRESULT rewind_graph(GRAPH *graph) {
    HRESULT hr = S_OK;
    cancel_starter(graph);
    EnterCriticalSection(&graph->lock);
    if (graph->state == RUNNING) { tell_all(graph, ORDER_PAUSE); }
    graph->rolling = FALSE;
    graph->reached = 0;
    EnterCriticalSection(&graph->notice_lock);
    graph->done = 0;
    graph->completed = FALSE;
    LeaveCriticalSection(&graph->notice_lock);
    if (graph->state != STOPPED && graph->movie != NULL) {
        restart_movie(graph->movie);
        graph->starter = CreateThread(NULL, 0, starter_thread, graph, 0, NULL);
        hr = S_FALSE;
    }
    LeaveCriticalSection(&graph->lock);
    return hr;
}

static BOOL has_song(GRAPH *graph) { return graph->filters == NULL; }

static HRESULT change(GRAPH *graph, STATE wanted) {
    HRESULT hr = S_OK;
    STATE before;
    BOOL waiting;
    EnterCriticalSection(&graph->lock);
    before = graph->state;
    waiting = before != STOPPED && WaitForSingleObject(graph->starter, 0) == 0x102u;
    if (before == wanted) { LeaveCriticalSection(&graph->lock); return waiting ? S_FALSE : S_OK; }
    if (before == STOPPED) {
        if (graph->reached != 0 || graph->completed) { CrtUnsupported("IMediaControl", "流した後で止めたグラフを、位置を戻さずに流すこと"); }
        if (!graph->clock_chosen) { choose_clock(graph); graph->own_clock = TRUE; }
        graph->sorted = TRUE;
    } else if (before == RUNNING) {
        graph->reached = stream_time(graph);
        graph->rolling = FALSE;
    }
    graph->state = wanted;
    if (before == STOPPED || wanted == PAUSED) {
        hr = tell_all(graph, ORDER_PAUSE);
        if (hr < 0) { LeaveCriticalSection(&graph->lock); return hr; }
    }
    if (hr == S_FALSE) {
        if (!waiting) {
            if (graph->starter != NULL) { CloseHandle(graph->starter); }
            graph->starter = CreateThread(NULL, 0, starter_thread, graph, 0, NULL);
        }
    } else if (!waiting) {
        /* 用意しただけの一時停止からの Run は、用意を終えた知らせを繰り返さない。走ってからの一時停止ならまた知らせる。 */
        if (wanted == PAUSED || graph->ran) { announce(graph, EC_PAUSED, S_OK, 0); }
        if (wanted == RUNNING) { roll(graph); }
    }
    LeaveCriticalSection(&graph->lock);
    return waiting ? S_FALSE : hr;
}
static HRESULT WINAPI control_run(void *self) {
    GRAPH *graph = GRAPH_OF(self);
    return has_song(graph) ? PLAIN(song_face(graph, SONG_CONTROL), 7) : change(graph, RUNNING);
}
static HRESULT WINAPI control_pause(void *self) {
    GRAPH *graph = GRAPH_OF(self);
    return has_song(graph) ? PLAIN(song_face(graph, SONG_CONTROL), 8) : change(graph, PAUSED);
}
static HRESULT WINAPI control_stop(void *self) {
    GRAPH *graph = GRAPH_OF(self);
    if (has_song(graph)) { return PLAIN(song_face(graph, SONG_CONTROL), 9); }
    halt(graph, TRUE);
    return S_OK;
}
/* 切り替えが済んだか。一時停止は描き手の用意で済み、用意を終えた知らせ (starter が送る) より早いことがある。走るのは starter の後。 */
static BOOL settled(GRAPH *graph) {
    BOOL paused, waiting;
    EnterCriticalSection(&graph->lock);
    paused = graph->state == PAUSED;
    waiting = graph->starter != NULL && WaitForSingleObject(graph->starter, 0) != 0;
    LeaveCriticalSection(&graph->lock);
    return !waiting || (paused && all_ready(graph));
}
/* 切り替えが済むまで、長くても `timeout` ミリ秒待つ。 */
static HRESULT WINAPI control_state(void *self, LONG timeout, DWORD *state) {
    GRAPH *graph = GRAPH_OF(self);
    DWORD waited;
    BOOL done;
    if (has_song(graph)) { return ((HRESULT(WINAPI *)(void *, LONG, DWORD *))SLOT(song_face(graph, SONG_CONTROL), 10))(song_face(graph, SONG_CONTROL), timeout, state); }
    done = settled(graph);
    for (waited = 0; !done && waited < (DWORD)timeout; waited++) {
        Sleep(1);
        done = settled(graph);
    }
    EnterCriticalSection(&graph->lock);
    *state = graph->state;
    LeaveCriticalSection(&graph->lock);
    return done ? S_OK : VFW_S_STATE_INTERMEDIATE;
}
static HRESULT WINAPI control_absent(void) {
    CrtUnsupported("IMediaControl", "測っていない方法");
    return E_NOTIMPL;
}
/* 並びは control.h の宣言の順。 */
static void *const CONTROL_TABLE[] = {
    (void *)graph_query, (void *)graph_add, (void *)graph_release,
    (void *)control_absent, (void *)control_absent, (void *)control_absent, (void *)control_absent, /* IDispatch */
    (void *)control_run, (void *)control_pause, (void *)control_stop, (void *)control_state,
    (void *)control_absent, (void *)control_absent, (void *)control_absent, (void *)control_absent, (void *)control_absent,
};

/* ---- IMediaFilter (グラフの面) ---- */
static HRESULT WINAPI filter_set_clock(void *self, void *clock) {
    GRAPH *graph = GRAPH_OF(self);
    EnterCriticalSection(&graph->lock);
    if (graph->state != STOPPED) { CrtUnsupported("IMediaFilter", "測っていない方法か使い方"); }
    graph->clock_chosen = TRUE;
    graph->own_clock = FALSE;
    set_clock(graph, clock);
    announce(graph, EC_CLOCK_CHANGED, 0, 0);
    LeaveCriticalSection(&graph->lock);
    return S_OK;
}
static HRESULT WINAPI filter_get_clock(void *self, void **clock) {
    GRAPH *graph = GRAPH_OF(self);
    EnterCriticalSection(&graph->lock);
    *clock = graph->clock;
    if (*clock != NULL) { ADDREF(*clock); }
    LeaveCriticalSection(&graph->lock);
    return S_OK;
}
static HRESULT WINAPI filter_absent(void) {
    CrtUnsupported("IMediaFilter", "測っていない方法か使い方");
    return E_NOTIMPL;
}
static void *const FILTER_TABLE[] = {
    (void *)graph_query, (void *)graph_add, (void *)graph_release, (void *)filter_absent, (void *)filter_absent, (void *)filter_absent,
    (void *)filter_absent, (void *)filter_absent, (void *)filter_set_clock, (void *)filter_get_clock,
};
