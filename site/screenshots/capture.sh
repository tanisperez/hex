#!/usr/bin/env bash
# Regenerates the screenshots of the website into site/img/, light and dark:
#
#   site/screenshots/capture.sh [SHOT...]      (make screenshots takes them all)
#
# The release binary runs in a headless sway of its own, inside bubblewrap with a made-up home and
# CUSTOMERS.DAT, a made-up file of a mainframe: nothing shows on the desktop, no real file can appear,
# and the clipboard and the settings of the user are never touched.
# Needs a C compiler, sway, wtype, grim, jq, bwrap, ImageMagick, Python with GTK 4, NumPy and Pillow,
# and the pointer of the UI tests
# (~/.local/share/wl-test/wl-input, section 17 of the shared rules) or WL_INPUT=<its path>.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
bin=${HEX_BIN:-$root/target/release/hex}
here=$root/site/screenshots
out=$root/site/img
work=$root/target/screenshots
pointer=${WL_INPUT:-$HOME/.local/share/wl-test/wl-input/target/release/wl-input}
# Logical size of the window, its place, and the shadow around it, which is in the image with the round
# corners of the window. At this scale the images are 1860 x 1185.
width=1200 height=750 scale=1.5 left=100 top=75 shadow=20
all=(hero editing records find encodings information settings)

die() { echo "capture.sh: $*" >&2; exit 1; }
for tool in cc sway swaymsg wtype grim jq bwrap magick; do
    command -v "$tool" >/dev/null || die "$tool not found"
done
[[ -x $bin ]] || die "no release binary, run make release first"
[[ -x $pointer ]] || die "no virtual pointer at $pointer"

mkdir -p "$work" "$out"
runtime=$(mktemp -d)
chmod 700 "$runtime"
sway_pid='' app_pid='' pointer_pid='' backdrop_pid=''
cleanup() {
    for pid in $app_pid $backdrop_pid $pointer_pid $sway_pid; do kill "$pid" 2>/dev/null || true; done
    rm -rf "$runtime"
}
trap cleanup EXIT

# The compositor.
cat >"$work/sway.conf" <<CONF
output HEADLESS-1 resolution 2100x1350 position 0 0 scale $scale
default_border none
default_floating_border none
focus_follows_mouse no
for_window [all] floating enable
for_window [app_id="codes.tanis.backdrop"] floating disable
no_focus [app_id="codes.tanis.backdrop"]
CONF
export XDG_RUNTIME_DIR=$runtime
unset DISPLAY WAYLAND_DISPLAY SWAYSOCK DBUS_SESSION_BUS_ADDRESS
# sway announces neither minimize nor maximize, and the app hides the buttons nobody honors. It runs
# from a copy, since the loader ignores LD_PRELOAD for the installed one, which has capabilities.
cc -shared -fPIC -o "$work/window-buttons.so" "$here/window-buttons.c" -ldl
cp "$(command -v sway)" "$work/sway"
LD_PRELOAD=$work/window-buttons.so WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 \
    "$work/sway" -c "$work/sway.conf" >"$work/sway.log" 2>&1 &
sway_pid=$!
for _ in $(seq 50); do
    sleep 0.1
    SWAYSOCK=$(find "$runtime" -name 'sway-ipc.*.sock' | head -n 1)
    WAYLAND_DISPLAY=$(find "$runtime" -name 'wayland-?' -printf '%f\n' | head -n 1)
    [[ -z $SWAYSOCK || -z $WAYLAND_DISPLAY ]] || break
done
[[ -n $SWAYSOCK && -n $WAYLAND_DISPLAY ]] || die "sway did not start, see $work/sway.log"
export SWAYSOCK WAYLAND_DISPLAY

mkfifo "$runtime/pointer"
"$pointer" <"$runtime/pointer" >"$work/pointer.log" 2>&1 &
pointer_pid=$!
exec 3>"$runtime/pointer"

# What is behind the window: black, and white after a USR1.
python3 "$here/backdrop.py" 2>"$work/backdrop.log" &
backdrop_pid=$!
for _ in $(seq 50); do
    sleep 0.1
    ! swaymsg -t get_tree | grep -q codes.tanis.backdrop || break
done

# point X Y: moves the pointer to a place of the window. wl-input counts a screen of 1600 x 1000.
point() {
    echo "move $((($1 + left) * 1600 / 1400)) $((($2 + top) * 1000 / 900))" >&3
    sleep 0.15
}
press() { echo "$1" >&3; sleep 0.15; }

# keys ARGS: wtype, with a Shift first so the client takes its keymap before the keys that matter.
keys() { wtype -k Shift_L -s 120 "$@"; sleep 0.4; }

# launch THEME: a fresh home and the app with the file.
launch() {
    local theme=$1 home=$work/run
    swaymsg -q "output HEADLESS-1 resolution 2100x1350"
    rm -rf "$home"
    mkdir -p "$home/.config/hex"
    cp "$here/CUSTOMERS.DAT" "$home/"
    cat >"$home/.config/hex/settings.toml" <<TOML
language = "en"
theme = "$theme"
check_updates = false
open_as = "${AS:-ebcdic}"
TOML
    bwrap --ro-bind / / --dev-bind /dev /dev --proc /proc --tmpfs /tmp --tmpfs /home --tmpfs /run \
        --bind "$home" /home/alex --ro-bind "$bin" /tmp/hex \
        --bind "$runtime" /tmp/runtime --unshare-pid --die-with-parent --chdir /home/alex \
        --clearenv --setenv HOME /home/alex --setenv PATH /usr/bin --setenv LANG en_US.UTF-8 \
        --setenv XDG_RUNTIME_DIR /tmp/runtime --setenv WAYLAND_DISPLAY "$WAYLAND_DISPLAY" \
        --setenv HEX_OPEN "${OPEN:-}" \
        /tmp/hex CUSTOMERS.DAT >"$work/app.log" 2>&1 &
    app_pid=$!
    local _
    for _ in $(seq 60); do
        sleep 0.25
        [[ -z $(rect) ]] || break
    done
    [[ -n $(rect) ]] || die "the window did not open, see $work/app.log"
    # The window may still be opening and miss the first one.
    for _ in $(seq 10); do
        swaymsg -q "[app_id=codes.tanis.hex] resize set $width $height, move position $left $top"
        sleep 0.4
        [[ $(rect) != "$left,$top ${width}x$height" ]] || break
    done
    [[ $(rect) == "$left,$top ${width}x$height" ]] || die "the window has another size: $(rect)"
    sleep 1.5
}

# The window as grim wants it: X,Y WxH.
rect() {
    swaymsg -t get_tree | jq -r '.. | objects | select(.app_id? == "codes.tanis.hex")
        | .rect | "\(.x),\(.y) \(.width)x\(.height)"' | head -n 1
}

quit() {
    kill "$app_pid" 2>/dev/null || true
    wait "$app_pid" 2>/dev/null || true
    app_pid=''
    sleep 0.3
}

# save NAME THEME: captures the window with its shadow and closes it. Over black and over white, to get
# the transparency of the shadow and of the corners back.
save() {
    local region="$((left - shadow)),$((top - shadow)) $((width + 2 * shadow))x$((height + 2 * shadow))"
    grim -g "$region" "$work/black.png"
    kill -USR1 "$backdrop_pid"
    sleep 0.5
    grim -g "$region" "$work/white.png"
    kill -USR1 "$backdrop_pid"
    python3 "$here/unmatte.py" "$work/black.png" "$work/white.png" "$work/$1-$2.png"
    magick "$work/$1-$2.png" -quality 88 -define webp:method=6 -define webp:alpha-quality=90 \
        "$out/$1-$2.webp"
    echo "$1-$2.webp $(magick identify -format '%wx%h' "$out/$1-$2.webp")"
    quit
}

# field OFFSET: goes to a COMP-3 field of 6 bytes and selects it.
field() {
    keys -M ctrl -k g -m ctrl && keys "$1" -k Return
    for _ in 1 2 3 4 5; do keys -M shift -k Right -m shift; done
}

shot() {
    local name=$1 theme=$2
    case $name in
    hero)
        launch "$theme"
        field 0x33
        ;;
    editing)
        # The name of the city, a code, and the balance in the inspector.
        launch "$theme"
        keys -M ctrl -k g -m ctrl && keys 0x20 -k Return
        keys -k Tab && keys "LUGO  " && keys -k Tab
        field 0x33
        point 1040 537 && press "click left"
        keys 5250
        point 600 740
        ;;
    records)
        OPEN=records launch "$theme"
        field 0xD3
        ;;
    find)
        OPEN="find" launch "$theme"
        keys LUGO && sleep 1 && keys -k F3 && keys -k F3
        ;;
    encodings) OPEN=encodings launch "$theme" ;;
    information) OPEN=information launch "$theme" ;;
    settings) OPEN=settings-view launch "$theme" ;;
    *) die "unknown shot $name (${all[*]})" ;;
    esac
    sleep 1.5
    save "$name" "$theme"
}

[[ $# -gt 0 ]] || set -- "${all[@]}"
for name in "$@"; do
    for theme in ${THEMES:-light dark}; do shot "$name" "$theme"; done
done
