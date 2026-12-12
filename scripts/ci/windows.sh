#!/usr/bin/env bash
# Windows 実機で縦断シナリオのゲストを動かし、guest/<名前>.golden と終了コード (既定は 42、
# exits に書いたゲストはその値) に一致することを確かめる。guest/<名前>.stderr があれば、標準エラーも
# それと比べる。続けて同じ実行ファイルを sake (実ホスト) でも動かし、同じ結果になることを
# 確かめる (実機・sake の実ホスト・sake の偽ホスト (cargo test) の三者が一致する)。
#
# 先に全てのゲストを実機で確かめてから sake を動かす (実機の出力が golden と違えば、その差を
# 先に全て出す)。
set -euo pipefail

cd "$(dirname "$0")/../.."

# 実機と比べるゲスト。guest/ の全ての .golden がここにある (sake-lint の golden-on-windows)。
guests=(headless window gdi audio dsound input gui ddraw ddflip ddpal dddc ddlock ddkey ddclip ddcaps ddenum ddquery ddsurfq ddmode ddrest ddlegacy ddobj ddver ddover ddstretch gdihatch gdipat gdiblend gditrans gdimask gdiplg gdigrad gdistr gdiline gdicurve gdiellsweep gdipoly gdiround gdiframe gdibits gdistretch gditodev gdiget gdirect gdiarc gdirgn gdirgn2 gdiellrgn gdiclip gdifont gdifont0 gdidraw gditext compute tls critsec dll x87 crt slots process environ crtstart seek cp932 stdio printf threadexit jump locale locks atof signal abort amsgexit modules mutex clock dynamic mmtimer image owndc keyboard acp mbcs nls version frame sdlwindow screen cursor joystick heap semaphore track capture calendar tangent folders wavetext mfstack mfinvalid mfzero mfdenormal mfoverflow mfunderflow mfinexact seh sehunhandled sehsearch sehrefuse sehdisposition sehsafe sehnoseh sehbottom vmfail addr16 vquery globalmem registry lstr lcdump loadex imgwrite loadstr metrics devcaps metricfirst sehunwindro sehbadtarget palette stock icons muldiv atoms spi heapcreate envw rescursor spifirst monitors ctype compcheck procid casemap namedmutex fonts curdir spikrkr windir sse xmunhandled resicon oemchar accel menu coinit timecaps charlower delphiapp suspended affinity krkrboot mixer tickcount mcistring filesec findfile krkrpaths devbitmap krkrmisc kmisc widefiles wndthread dostime wintext findres dcstate exename menustate setmenu setmenuerr killmenu showframed menuicon createerr iconerr onceadjust oncemetrics oncemenu iconfirst onceinfo oncepopup onceadjustex oncemisc iconadjust oncesetitem onceinput oncedraw oncepeek olepicture dibcaps translateaccel createfont insertmenu fontenum fontselect d3d7enum d3dver d3d7dev d3d7draw d3d7tri d3d7line d3d7fmt d3d7rt d3d7vp d3d7tex d3d7idx d3d7blend d3d7atest d3d7tss d3d7tex32 d3d7xform d3d7vb d3d7ckey d3d7vert d3d7light d3d7zbuf d3d7pv d3d7misc d3d7fog d3d7csv d3d7pvs d3d7sb d3d7clip d3d7dps d3d7load)
guests=(headless window gdi audio dsound input gui ddraw ddflip ddpal dddc ddlock ddkey ddclip ddcaps ddenum ddquery ddsurfq ddmode ddrest ddlegacy ddobj ddver ddover ddstretch gdihatch gdipat gdiblend gditrans gdimask gdiplg gdigrad gdistr gdiline gdicurve gdiellsweep gdipoly gdiround gdiframe gdibits gdistretch gditodev gdiget gdirect gdiarc gdirgn gdirgn2 gdiellrgn gdiclip gdifont gdifont0 gdidraw gditext compute tls critsec dll x87 crt slots process environ crtstart seek cp932 stdio printf threadexit jump locale locks atof signal abort amsgexit modules mutex clock dynamic mmtimer image owndc keyboard acp mbcs nls version frame sdlwindow screen cursor joystick heap semaphore track capture calendar tangent folders wavetext mfstack mfinvalid mfzero mfdenormal mfoverflow mfunderflow mfinexact seh sehunhandled sehsearch sehrefuse sehdisposition sehsafe sehnoseh sehbottom vmfail addr16 vquery globalmem registry lstr lcdump loadex imgwrite loadstr metrics devcaps metricfirst sehunwindro sehbadtarget palette stock icons muldiv atoms spi heapcreate envw rescursor spifirst monitors ctype compcheck procid casemap namedmutex fonts curdir spikrkr windir sse xmunhandled resicon oemchar accel menu coinit timecaps charlower delphiapp suspended affinity krkrboot mixer tickcount mcistring filesec findfile krkrpaths devbitmap krkrmisc kmisc widefiles wndthread dostime wintext findres dcstate exename menustate setmenu setmenuerr killmenu showframed menuicon createerr iconerr onceadjust oncemetrics oncemenu iconfirst onceinfo oncepopup onceadjustex oncemisc iconadjust oncesetitem onceinput oncedraw oncepeek olepicture dibcaps translateaccel createfont insertmenu fontenum fontselect d3d7enum d3dver d3d7draw d3d7tri d3d7line d3d7fmt d3d7rt d3d7vp d3d7tex d3d7idx d3d7blend d3d7atest d3d7tss d3d7tex32 d3d7xform d3d7vb d3d7ckey d3d7vert d3d7light d3d7zbuf d3d7pv d3d7misc d3d7fog d3d7csv d3d7pvs d3d7sb d3d7clip d3d7dps d3d7load)
# sake (実ホスト) へ渡すゲストごとの設定。CI の Windows には仮想の音声装置を入れる
# (scripts/ci/audio-device.ps1) ので、どのゲストも既定の設定 (仮想の装置が一つ) で比べる。
# CI の Windows の ANSI コードページは 1252 なので、sake の既定 (932) と違う値を読むゲストは
# 1252 で動かす (cargo test の翻訳した実行も同じ設定。sake-lint の golden-on-windows)。
declare -A options=([insertmenu]="--codepage 1252" [createfont]="--codepage 1252" [translateaccel]="--codepage 1252" [dibcaps]="--codepage 1252" [olepicture]="--codepage 1252" [oncepeek]="--codepage 1252" [oncedraw]="--codepage 1252" [onceinput]="--codepage 1252" [oncesetitem]="--codepage 1252" [iconadjust]="--codepage 1252" [oncemisc]="--codepage 1252" [onceadjustex]="--codepage 1252" [oncepopup]="--codepage 1252" [onceinfo]="--codepage 1252" [iconfirst]="--codepage 1252" [oncemenu]="--codepage 1252" [oncemetrics]="--codepage 1252" [onceadjust]="--codepage 1252" [iconerr]="--codepage 1252" [createerr]="--codepage 1252" [menuicon]="--codepage 1252" [showframed]="--codepage 1252" [killmenu]="--codepage 1252" [setmenuerr]="--codepage 1252" [setmenu]="--codepage 1252" [menustate]="--codepage 1252" [filesec]="--codepage 1252" [mcistring]="--codepage 1252" [tickcount]="--codepage 1252" [mixer]="--codepage 1252" [timecaps]="--codepage 1252" [coinit]="--codepage 1252" [menu]="--codepage 1252" [accel]="--codepage 1252" [windir]="--codepage 1252" [acp]="--codepage 1252" [mbcs]="--codepage 1252" [nls]="--codepage 1252" [version]="--codepage 1252" [frame]="--codepage 1252" [sdlwindow]="--codepage 1252" [screen]="--codepage 1252" [cursor]="--codepage 1252" [joystick]="--codepage 1252" [heap]="--codepage 1252" [semaphore]="--codepage 1252" [track]="--codepage 1252" [capture]="--codepage 1252" [calendar]="--codepage 1252" [tangent]="--codepage 1252" [folders]="--codepage 1252" [wavetext]="--codepage 1252" [lcdump]="--codepage 1252" [loadstr]="--codepage 1252" [metrics]="--codepage 1252" [devcaps]="--codepage 1252" [metricfirst]="--codepage 1252" [palette]="--codepage 1252" [stock]="--codepage 1252" [icons]="--codepage 1252" [muldiv]="--codepage 1252" [atoms]="--codepage 1252" [spi]="--codepage 1252" [heapcreate]="--codepage 1252" [envw]="--codepage 1252" [rescursor]="--codepage 1252" [spifirst]="--codepage 1252" [monitors]="--codepage 1252" [ctype]="--codepage 1252" [compcheck]="--codepage 1252" [procid]="--codepage 1252" [casemap]="--codepage 1252" [namedmutex]="--codepage 1252" [curdir]="--codepage 1252" [fonts]="--codepage 1252" [spikrkr]="--codepage 1252" [resicon]="--codepage 1252" [oemchar]="--codepage 1252" [charlower]="--codepage 1252" [delphiapp]="--codepage 1252" [suspended]="--codepage 1252" [affinity]="--codepage 1252" [krkrboot]="--codepage 1252" [findfile]="--codepage 1252" [krkrpaths]="--codepage 1252" [devbitmap]="--codepage 1252" [krkrmisc]="--codepage 1252" [widefiles]="--codepage 1252" [wndthread]="--codepage 1252" [dostime]="--codepage 1252" [wintext]="--codepage 1252" [findres]="--codepage 1252" [dcstate]="--codepage 1252" [exename]="--codepage 1252" [fontenum]="--codepage 1252" [fontselect]="--codepage 1252")
# 42 以外の終了コードで終わるゲスト (abort は 3、_amsg_exit は 255、mf* は処理されなかった x87 の例外の
# 番号 STATUS_FLOAT_*、xmunhandled は SSE の例外の STATUS_FLOAT_MULTIPLE_TRAPS)。
declare -A exits=([abort]=3 [amsgexit]=255 [mfstack]=3221225618 [mfinvalid]=3221225616 [mfzero]=3221225614 [mfdenormal]=3221225616 [mfoverflow]=3221225617 [mfunderflow]=3221225619 [mfinexact]=3221225615 [sehunhandled]=3221225477 [sehsearch]=3221225477 [sehsafe]=3221225477 [sehnoseh]=3221225477 [xmunhandled]=3221226165)

out="target/guest"
cargo run -q --locked -p sake-testkit --bin sake-guest -- "$out"
# 実機の終了コードは 32 ビットで読む (bash の $? は下位 8 ビットだけ)。
cargo build -q --locked -p sake-testkit --bin exit-code
failed=0

check() {
    local who="$1" name="$2" got="$3" code="$4" err="$5"
    local golden="guest/$name.golden"
    local want="${exits[$name]:-42}"
    # sake (実ホスト) の終了コードは、ホストの都合で下位 8 ビットに切り詰める。
    if [ "$who" != "Windows 実機" ]; then
        want=$((want & 255))
    fi
    if ! cmp -s "$got" "$golden"; then
        echo "$who の $name の出力が $golden と違う:" >&2
        diff "$golden" "$got" >&2 || true
        echo "($who の $name の終了コード: $code)" >&2
        failed=1
        return
    fi
    if [ -f "guest/$name.stderr" ] && ! cmp -s "$err" "guest/$name.stderr"; then
        echo "$who の $name の標準エラーが guest/$name.stderr と違う:" >&2
        diff "guest/$name.stderr" "$err" >&2 || true
        failed=1
        return
    fi
    if [ "$code" != "$want" ]; then
        echo "$who の $name の終了コードが $want でない: $code" >&2
        failed=1
        return
    fi
    echo "ok        $who $name"
}

# ASCII でない名前で動かすゲスト (sake の試験も同じ名前を付ける。sake_testkit::EXENAME_FILE)。
declare -A names=([exename]="naïve_é.exe")
exe_of() {
    local name="$1"
    if [ -n "${names[$name]:-}" ]; then
        cp -f "$out/$name.exe" "$out/${names[$name]}"
        echo "$out/${names[$name]}"
    else
        echo "$out/$name.exe"
    fi
}

for name in "${guests[@]}"; do
    set +e
    code=$(timeout 120 target/debug/exit-code "$(exe_of "$name")" "target/windows-$name.txt" "target/windows-$name.err")
    set -e
    code="${code:-時間切れか動かせない}"
    check "Windows 実機" "$name" "target/windows-$name.txt" "$code" "target/windows-$name.err"
done
# 実機の環境差があっても sake 側の退行を同じ回で報告する。終了時に両方の失敗を反映する。
cargo build -q --locked --release -p sake
for name in "${guests[@]}"; do
    set +e
    # shellcheck disable=SC2086
    timeout 120 target/release/sake run "$(exe_of "$name")" ${options[$name]:-} > "target/sake-$name.txt" 2> "target/sake-$name.err"
    code=$?
    set -e
    check "sake (実ホスト)" "$name" "target/sake-$name.txt" "$code" "target/sake-$name.err"
done
exit "$failed"
