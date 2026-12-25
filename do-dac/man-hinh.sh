#!/bin/bash
# Trò chuyện với Mây trên màn hình ảo Linux, dùng Gemini thật và các ứng dụng giả trong man-hinh/.
#   GEMINI_API_KEY=... do-dac/man-hinh.sh <trang> <câu>...
#   do-dac/man-hinh.sh youtube "mở notepad" do-dac/noi-Puck-chưa-thấy.pcm
# <trang> là tên một tệp trong man-hinh/. Mỗi <câu> là chữ, hoặc tệp .wav/.pcm. Ảnh cuối lưu ở target/man-hinh.png.
# Cần: Xvfb, openbox, xdotool, ImageMagick và Chrome (đặt CHROME=... nếu máy để chỗ khác).
set -e
cd "$(dirname "$0")/.."
D=$PWD/do-dac/man-hinh
[ -f "$D/$1.html" ] && [ $# -ge 2 ] || { sed -n 2,6p "$0"; exit 1; }
CHROME=${CHROME:-$(ls /opt/pw-browsers/chromium-*/chrome-linux*/chrome 2>/dev/null | tail -1 || true)}
CHROME=${CHROME:-$(command -v google-chrome chromium chromium-browser | head -1)}
cargo build -q -p may-sim
T=$(mktemp -d)
pids=()
trap 'kill "${pids[@]}" 2>/dev/null; wait 2>/dev/null; rm -rf "$T"' EXIT
Xvfb -displayfd 3 -screen 0 1920x1080x24 3>"$T/so" >/dev/null 2>&1 & pids+=($!)
until [ -s "$T/so" ]; do sleep .1; done
export DISPLAY=:$(cat "$T/so")
openbox >/dev/null 2>&1 & pids+=($!)
app() { echo "$CHROME --no-sandbox --no-first-run --disable-gpu --lang=vi --user-data-dir=$T/ho-so --window-size=$2 --window-position=$3 --app=file://$D/$1.html"; }
export SIM_APP_NOTEPAD=$(app notepad 900,560 300,380) SIM_APP_ZALO=$(app zalo 760,560 1060,260)
export SIM_APP_CAI_DAT=$(app cai-dat 980,640 80,60) SIM_BROWSER=$(app web 1400,900 200,60)
export SIM_APP_SETTINGS=$SIM_APP_CAI_DAT
$(app "$1" 1500,950 60,40) >/dev/null 2>&1 & pids+=($!)
sleep 4
MAY_TRACE=1 "$(cargo metadata --format-version 1 --no-deps | sed -E 's/.*"target_directory":"([^"]+)".*/\1/')/debug/may-sim" "${@:2}" || true
mkdir -p target && import -window root target/man-hinh.png
echo "cửa sổ trước mặt: $(xdotool getactivewindow getwindowname)"
