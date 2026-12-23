#!/usr/bin/env bash
# パッチノートとファイルを、Discordのウェブフックで投稿する。
#
# 使い方：tools/post-discord.sh 文章.md [--send] ファイル...
#   --send を付けないと、確かめるだけで何も送らない。
#
# ウェブフックのURLは、知っている人なら誰でも投稿できる「合いかぎ」なので、
# Gitの外のファイルに置き、画面にも出さない。
set -euo pipefail

# 投稿先（チャンネルかスレッドの番号）
target=1585113282866454598
secret="${PERIHUB_WEBHOOK_FILE:-$USERPROFILE/perihub-webhook.txt}"
max_text=2000
max_bytes=$((10 * 1000 * 1000))

fail() { echo "中止：$1" >&2; exit 1; }

note="${1:-}"; shift || true
[ -f "$note" ] || fail "文章のファイルがありません"
send=no; files=()
for arg in "$@"; do
    if [ "$arg" = --send ]; then send=yes; else files+=("$arg"); fi
done

length=$(perl -CSD -0777 -ne 's/\s+\z//; print length' "$note")
[ "$length" -le "$max_text" ] || fail "文章が長すぎます（$length 文字。$max_text 文字まで）"
total=0
for file in "${files[@]}"; do
    [ -f "$file" ] || fail "ファイルがありません：$file"
    total=$((total + $(wc -c < "$file")))
done
[ "$total" -le "$max_bytes" ] || fail "ファイルが大きすぎます（$total バイト）"

# 名前やPC内の場所が混ざっていたら止める（ZIPの中身は、作るときに調べる）
name=$(basename "$USERPROFILE")
for file in "$note" "${files[@]}"; do
    if grep -a -q -i -F -e "$name" -e 'C:\Users' "$file"; then fail "個人の情報が入っています：$file"; fi
done

echo "文章：$length 文字、ファイル：${#files[@]} 個（$total バイト）"
if [ "$send" = no ]; then
    echo "確かめただけで、まだ何も送っていません。"
    exit 0
fi

[ -f "$secret" ] || fail "ウェブフックのファイルがありません（$secret）"
url=$(tr -d '\357\273\277\r\n\t ' < "$secret")
[[ "$url" =~ ^https://(ptb\.|canary\.)?discord(app)?\.com/api/webhooks/[0-9]+/[A-Za-z0-9_-]+$ ]] \
    || fail "ファイルの中身が、ウェブフックのURLではありません"

# URLはcurlの引数に書かず、標準入力から渡す（ほかのプログラムから見えないように）
call() { printf 'url = "%s"\n' "$1" | curl -sS --config - "${@:2}"; }

channel=$(call "$url" | perl -ne 'print $1 if /"channel_id":\s*"(\d+)"/')
[ -n "$channel" ] || fail "ウェブフックを確かめられません。消されていないか見てください"
query="?wait=true"
# ウェブフックの場所と違うときは、その中のスレッドとして投稿する
[ "$channel" = "$target" ] || query="$query&thread_id=$target"

body=$(mktemp); trap 'rm -f "$body"' EXIT
perl -CSD -MJSON::PP -0777 -ne '
    s/\s+\z//;
    print JSON::PP->new->encode({ content => $_, allowed_mentions => { parse => [] } });
' "$note" > "$body"
# Windowsのcurlは「/tmp/…」を開けないので、Windowsの書き方に直して渡す
args=(-F "payload_json=<$(cygpath -m "$body");type=application/json")
for i in "${!files[@]}"; do args+=(-F "files[$i]=@${files[$i]}"); done

result=$(call "$url$query" "${args[@]}" -w '\n%{http_code}')
code=${result##*$'\n'}
[ "$code" = 200 ] || fail "投稿できませんでした（番号 $code）"
echo "投稿しました。"
