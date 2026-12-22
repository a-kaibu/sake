/*
 * 音量と左右 (IBasicAudio)。動画の音は DirectSound のバッファへそのまま渡し、音楽は互換層のグラフに任せる。どちらも無ければ E_NOTIMPL。
 */

/* 動画の音の描き手。無ければ NULL。 */
static SOUND *movie_sound(GRAPH *graph) { return graph->movie != NULL && graph->movie->sound.buffer != NULL ? &graph->movie->sound : NULL; }

static HRESULT WINAPI audio_put_volume(void *self, LONG volume) {
    GRAPH *graph = GRAPH_OF(self);
    SOUND *sound = movie_sound(graph);
    if (has_song(graph)) { return ((HRESULT(WINAPI *)(void *, LONG))SLOT(song_face(graph, SONG_AUDIO), 7))(song_face(graph, SONG_AUDIO), volume); }
    if (sound == NULL) { return E_NOTIMPL; }
    if (volume < -10000 || volume > 0) { return E_INVALIDARG; }
    sound->volume = volume;
    return BUFFER_VOLUME(sound->buffer, volume);
}
static HRESULT WINAPI audio_get_volume(void *self, LONG *volume) {
    GRAPH *graph = GRAPH_OF(self);
    SOUND *sound = movie_sound(graph);
    if (has_song(graph)) { return ((HRESULT(WINAPI *)(void *, LONG *))SLOT(song_face(graph, SONG_AUDIO), 8))(song_face(graph, SONG_AUDIO), volume); }
    if (sound == NULL) { return E_NOTIMPL; }
    *volume = sound->volume;
    return S_OK;
}
static HRESULT WINAPI audio_put_balance(void *self, LONG balance) {
    GRAPH *graph = GRAPH_OF(self);
    if (has_song(graph)) { return ((HRESULT(WINAPI *)(void *, LONG))SLOT(song_face(graph, SONG_AUDIO), 9))(song_face(graph, SONG_AUDIO), balance); }
    CrtUnsupported("IBasicAudio", "動画の音の、測っていない方法");
    return E_NOTIMPL;
}
static HRESULT WINAPI audio_get_balance(void *self, LONG *balance) {
    GRAPH *graph = GRAPH_OF(self);
    if (has_song(graph)) { return ((HRESULT(WINAPI *)(void *, LONG *))SLOT(song_face(graph, SONG_AUDIO), 10))(song_face(graph, SONG_AUDIO), balance); }
    CrtUnsupported("IBasicAudio", "動画の音の、測っていない方法");
    return E_NOTIMPL;
}
static HRESULT WINAPI audio_absent(void) {
    CrtUnsupported("IBasicAudio", "動画の音の、測っていない方法");
    return E_NOTIMPL;
}
/* 並びは control.h の宣言の順。 */
static void *const AUDIO_TABLE[] = {
    (void *)graph_query, (void *)graph_add, (void *)graph_release,
    (void *)audio_absent, (void *)audio_absent, (void *)audio_absent, (void *)audio_absent, /* IDispatch */
    (void *)audio_put_volume, (void *)audio_get_volume, (void *)audio_put_balance, (void *)audio_get_balance,
};
