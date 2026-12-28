#!/bin/sh
# Creates the drafts folder of the current worktree, and prints the GitHub link that opens a form filled with a draft.
#
# Usage: draft.sh dir                                     create {worktree}/.jam-factory/drafts and print its path
#        draft.sh pr <owner/repo> <base> <branch> <file>  print the link to the new PR form
#        draft.sh issue <owner/repo> <file>               print the link to the new issue form
#
# The first line of <file> is "# {title}", and the rest is the body.

LC_ALL=C
export LC_ALL

max_bytes=8000

fail() {
  printf '%s\n' "$1" >&2
  exit 1
}

# Percent-encodes every byte of $1 except letters, digits, `-`, `.`, `_` and `~`.
encode() {
  printf '%s' "$1" | od -An -v -tx1 | awk '
    BEGIN {
      for (i = 0; i < 256; i++) {
        encoded[sprintf("%02x", i)] = sprintf("%%%02X", i)
      }

      for (i = 33; i < 127; i++) {
        char = sprintf("%c", i)

        if (char ~ /[A-Za-z0-9._~-]/) {
          encoded[sprintf("%02x", i)] = char
        }
      }
    }

    { for (i = 1; i <= NF; i++) printf "%s", encoded[$i] }
  '
}

check_repo() {
  case "$1" in
    *[!A-Za-z0-9._/-]* | /* | */ | */*/*) ;;
    */*) return ;;
  esac

  fail "The repo \"$1\" is not {owner}/{name}"
}

drafts_dir() {
  root=$(git rev-parse --show-toplevel 2>/dev/null)

  if [ -z "$root" ]; then
    fail 'This folder is not in a git worktree'
  fi

  dir="$root/.jam-factory"
  mkdir -p "$dir/drafts" || exit 1

  if [ ! -f "$dir/.gitignore" ]; then
    printf '*\n' >"$dir/.gitignore" || exit 1
  fi

  printf '%s\n' "$dir/drafts"
}

# Prints the form URL $1 with the title and the body of the draft file $2 in its query.
print_link() {
  if [ ! -f "$2" ]; then
    fail "There is no file $2"
  fi

  title=$(sed -n '1s/^# [[:space:]]*//p' <"$2")
  body=$(sed -e 1d -e '/[^[:space:]]/,$!d' <"$2")

  if [ -z "$title" ]; then
    fail "The first line of $2 is not \"# {title}\""
  fi

  link="$1title=$(encode "$title")"
  full_link="$link"

  if [ -n "$body" ]; then
    full_link="$link&body=$(encode "$body")"
  fi

  if [ -n "$body" ] && [ "${#full_link}" -gt "$max_bytes" ]; then
    full_link="$link"
    printf 'body left out: the link is too long\n' >&2
  fi

  printf '%s\n' "$full_link"
}

pr_link() {
  check_repo "$1"

  if [ -z "$2" ] || [ -z "$3" ]; then
    fail 'The base or the branch is empty'
  fi

  print_link "https://github.com/$1/compare/$(encode "$2")...$(encode "$3")?expand=1&" "$4"
}

issue_link() {
  check_repo "$1"

  print_link "https://github.com/$1/issues/new?" "$2"
}

case "$#:$1" in
  1:dir) drafts_dir ;;
  5:pr) pr_link "$2" "$3" "$4" "$5" ;;
  3:issue) issue_link "$2" "$3" ;;
  *) fail 'Usage: draft.sh dir | pr <owner/repo> <base> <branch> <file> | issue <owner/repo> <file>' ;;
esac
