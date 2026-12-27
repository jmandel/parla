#!/usr/bin/env bash
# Looks for what should not be published, in everything that a push of a branch would send: every version of every
# file, file names, commit messages and authors. Prints what it finds; the exit status is 1 if there is anything to look at.
#
#   scripts/check-publish.sh [branch]            (standard: HEAD)
#   ALSO='some-folder|some name' scripts/...     also looks for this extended regular expression, and does not store it here
#   OTHER=folder CLOSED=folder/in/it scripts/...  also lists files and long lines shared with a folder that must not be a
#                                                source; CLOSED (if given) is not opened
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
branch=${1:-HEAD}
large=$((500 * 1024))
self=scripts/check-publish.sh

declare -A patterns=(
  [secret]='-----BEGIN [A-Z ]*PRIVATE KEY|AKIA[0-9A-Z]{16}|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|sk-[A-Za-z0-9_-]{20,}|xox[abprs]-[A-Za-z0-9-]{10,}|AIza[0-9A-Za-z_-]{35}|eyJ[A-Za-z0-9_-]{15,}\.eyJ|(password|passwd|secret|api_?key|token)["'\'']?[[:space:]]*[:=][[:space:]]*["'\''][^"'\'' ]{8,}["'\'']'
  [e-mail]='[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}'
  [local-path]='/home/[a-z][a-z0-9_-]+|/Users/[A-Za-z][A-Za-z0-9_-]+|[A-Z]:\\+Users|\.agent-scratch'
  [model-name]='claude[- ]?(opus|sonnet|haiku|fable|[0-9])|\b(opus|sonnet|haiku|fable) ?[0-9]|\bgpt-?[0-9]|\bgemini\b|\bcodex\b'
  [session-link]='claude\.ai/|claude-session|\bsession_[0-9A-Za-z]{16,}'
)
[ -z "${ALSO:-}" ] || patterns[also]=$ALSO
# The attribution line of commits is meant to be there.
allowed='noreply@anthropic\.com'

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/blobs"

# One line for each version of each file: blob, name. The same contents under two names count once.
git rev-list --objects "$branch" | git cat-file --batch-check='%(objecttype) %(objectname) %(objectsize) %(rest)' |
  awk '$1 == "blob"' >"$work/list"
git log --format='%H%nAuthor %an <%ae>%nCommitter %cn <%ce>%n%B' "$branch" >"$work/messages"
while read -r _ blob _ name; do
  [ "$name" = "$self" ] || git cat-file blob "$blob" >"$work/blobs/$blob"
done <"$work/list"

report() { # title, then the lines on standard input
  local lines
  lines=$(cat)
  if [ -n "$lines" ]; then
    touch "$work/found"
    printf '\n== %s\n%s\n' "$1" "$lines"
  fi
}
name_of() { awk -v b="$1" '$2 == b { $1 = $2 = $3 = ""; sub(/^ +/, ""); print; exit }' "$work/list"; }

for kind in "${!patterns[@]}"; do
  {
    # Binary files are searched too (-a), but only what matched is printed. Each match is listed once for each file name.
    { cd "$work/blobs" && LC_ALL=C grep -raoiE -e "${patterns[$kind]}" . || true; } | sort | uniq -c | while read -r n line; do
      match=${line#*:}
      [[ $match =~ $allowed ]] && continue
      blob=${line%%:*}
      blob=${blob#./}
      name=$(name_of "$blob")
      where=history
      [ "$(git rev-parse -q --verify "$branch:$name" 2>/dev/null)" = "$blob" ] && where=now
      printf '%-8s %s: %s (%s times)\n' "$where" "$name" "${match:0:120}" "$n"
    done | sort -u
    grep -aoiE -e "${patterns[$kind]}" "$work/messages" | grep -vE "$allowed" | sort | uniq -c | sed 's/^ */commits  /' || true
    awk '{ $1 = $2 = $3 = ""; print }' "$work/list" | sort -u | grep -iE -e "${patterns[$kind]}" | sed 's/^ */name     /' || true
  } | report "$kind"
done

awk -v large=$large '$3 > large { size = int($3 / 1024); $1 = $2 = $3 = ""; print size " KB" $0 }' "$work/list" | sort -rn | uniq | report "files over $((large / 1024)) KB"

if [ -n "${OTHER:-}" ]; then
  python3 scripts/same_text.py "$work/blobs" "$work/list" "$OTHER" ${CLOSED:+"$CLOSED"} | report "shared with $OTHER"
fi

printf '\n%s commits, %s versions of files, %s compressed.' "$(git rev-list --count "$branch")" "$(wc -l <"$work/list")" \
  "$(git rev-list --objects "$branch" | git pack-objects --stdout -q | wc -c | numfmt --to=iec)"
if [ -e "$work/found" ]; then
  echo
  exit 1
fi
echo " Nothing found."
