/*
 * 動画の部品を作り、つなぎ、流し始め、止め、巻き戻し、片づけること。
 */

/* 一つの DLL の中に一つの面の表の並び。 */
static void *const SOUND_TABLE[] = {(void *)in_absent, (void *)part_add, (void *)part_release};

static MOVIE *open_movie(GRAPH *graph) {
    static void *const *const TABLES[PARTS] = {
        IN_TABLE, IN_ABSENT_TABLE, IN_ABSENT_TABLE, SPLITTER_TABLE, SPLIT_TABLE, OUT_TABLE, OUT_SEEKING_TABLE, QUALITY_TABLE, DECODER_TABLE, SOUND_TABLE,
    };
    MOVIE *movie = take(sizeof *movie);
    int i;
    if (movie == NULL) { return NULL; }
    for (i = 0; i < PARTS; i++) {
        movie->part[i].table = TABLES[i];
        movie->part[i].movie = movie;
    }
    movie->graph = graph;
    movie->stream = MpegOpen();
    movie->quit = CreateEventA(NULL, TRUE, FALSE, NULL);
    movie->drained = CreateEventA(NULL, FALSE, FALSE, NULL);
    movie->picture_fed = CreateEventA(NULL, FALSE, FALSE, NULL);
    return movie;
}
static void *movie_input(MOVIE *movie) { return &movie->part[PART_IN]; }

/* 源とつないだ後で、映像と音を描き手へつなぐ。 */
static HRESULT render_movie(MOVIE *movie) {
    movie->graph->renderers = 0;
    if (movie->facts.pictures) {
        if (each_open_input(movie->graph, connect_mpeg, movie)) { CrtUnsupported("IGraphBuilder::Render", "RGB24・RGB32・YUY2 の他の形で絵を受ける描き手"); }
        if (!each_open_input(movie->graph, connect_picture, movie)) { CrtUnsupported("IGraphBuilder::Render", "映像を受ける描き手の無いグラフ"); }
        movie->graph->renderers++;
    }
    if (movie->facts.sounds) {
        if (!open_sound(movie)) { CrtUnsupported("IGraphBuilder::Render", "音の装置を使えないグラフ"); }
        movie->graph->renderers++;
    }
    return S_OK;
}

/* 止まっている所から流し始める。描き手が入れ物を使えるようにした後で呼ぶ。 */
static void pause_movie(MOVIE *movie) {
    if (movie->flowing) {
        if (movie->sound.buffer != NULL) { BUFFER_STOP(movie->sound.buffer); }
        return;
    }
    movie->flowing = TRUE;
    ResetEvent(movie->quit);
    POOL_COMMIT(movie->reading);
    if (movie->target != NULL) {
        POOL_COMMIT(movie->pool);
        movie->picture_thread = CreateThread(NULL, 0, picture_thread, movie, 0, NULL);
    }
    if (movie->sound.buffer != NULL) { movie->sound.thread = CreateThread(NULL, 0, sound_thread, movie, 0, NULL); }
    movie->read_thread = CreateThread(NULL, 0, read_thread, movie, 0, NULL);
}
static void run_movie(MOVIE *movie) {
    if (movie->sound.buffer != NULL) {
        BUFFER_PLAY(movie->sound.buffer);
        SetEvent(movie->sound.kicked);
    }
}
/* 音が鳴り始める用意を終えたか。 */
static BOOL movie_ready(MOVIE *movie) { return movie->sound.buffer == NULL || WaitForSingleObject(movie->sound.primed, 0) == 0; }

static void join_thread(HANDLE *thread) {
    if (*thread == NULL) { return; }
    WaitForSingleObject(*thread, INFINITE);
    CloseHandle(*thread);
    *thread = NULL;
}
/* 流れを止め、三つのスレッドの終わりを待つ。描き手が Receive から戻るようにした (止めたか流した) 後で呼ぶ。 */
static void still_movie(MOVIE *movie) {
    if (!movie->flowing) { return; }
    SetEvent(movie->quit);
    if (movie->sound.buffer != NULL) { BUFFER_STOP(movie->sound.buffer); }
    join_thread(&movie->picture_thread);
    join_thread(&movie->sound.thread);
    POOL_DECOMMIT(movie->reading);
    READER_BEGIN_FLUSH(movie->reader);
    join_thread(&movie->read_thread);
    READER_END_FLUSH(movie->reader);
    movie->flowing = FALSE;
}
static void stop_movie(MOVIE *movie) {
    if (movie->pool != NULL) { POOL_DECOMMIT(movie->pool); }
    still_movie(movie);
}
/* 流れの初めへ戻す。止まっている間に呼ぶ。 */
static void rewind_movie(MOVIE *movie) {
    MpegRewind(movie->stream);
    rewind_sound(&movie->sound);
}
/* 流れている動画を初めから流し直す。 */
static void restart_movie(MOVIE *movie) {
    if (movie->target != NULL) { PIN_BEGIN_FLUSH(movie->target); }
    still_movie(movie);
    if (movie->target != NULL) { PIN_END_FLUSH(movie->target); }
    rewind_movie(movie);
    pause_movie(movie);
}

/* つなぎを外して捨てる。止まっている間に、足されたフィルタのピンを外した後で呼ぶ。 */
static void close_movie(MOVIE *movie) {
    out_disconnect(&movie->part[PART_OUT]);
    leave_source(movie);
    close_sound(&movie->sound);
    MpegClose(movie->stream);
    CloseHandle(movie->quit);
    CloseHandle(movie->drained);
    CloseHandle(movie->picture_fed);
    give(movie);
}
