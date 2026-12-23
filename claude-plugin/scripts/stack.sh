#!/bin/sh
# Reads and writes the stack file of the current worktree, {worktree}/.jam-factory/stack.json.
#
# Usage: stack.sh show [parent]        print the stack state, against [parent] or the recorded parent
#        stack.sh sync                 set the sync point to HEAD and list the child worktrees with their session names
#        stack.sh set <parent> <fork>  record the parent and the fork commit
#        stack.sh hook                 print what needs a rebase or a sync, for a Claude hook

LC_ALL=C
export LC_ALL

fail() {
  printf '%s\n' "$1" >&2
  exit 1
}

# Prints the value of the string key $2 in the stack file $1.
value() {
  sed -n "s/.*\"$2\"[[:space:]]*:[[:space:]]*\"\([^\"]*\)\".*/\1/p" "$1" 2>/dev/null | head -n 1
}

# Prints the value of the key $2 in the stack file $1 when it is a commit hash.
hash_value() {
  hash=$(value "$1" "$2")

  case "$hash" in
    '' | *[!0-9a-f]*) ;;
    *) printf '%s\n' "$hash" ;;
  esac
}

# Prints the full hash of the commit $1.
commit() {
  git rev-parse --verify --quiet --end-of-options "$1^{commit}" 2>/dev/null
}

is_ancestor() {
  git merge-base --is-ancestor "$1" "$2" 2>/dev/null
}

short() {
  printf '%.7s' "$1"
}

# Prints the branch of the main checkout, the first entry of the worktree list.
main_branch() {
  git worktree list --porcelain | awk '/^$/ { exit } /^branch / { print substr($0, 19) }'
}

# Prints the folder of the worktree on the branch $1.
worktree_of() {
  git worktree list --porcelain | awk -v ref="branch refs/heads/$1" '
    /^worktree / { path = substr($0, 10) }
    $0 == ref { print path }
  '
}

# Prints the session name of the worktree $1, {org}/{repo}/{worktree}.
session_name() {
  printf '%s\n' "$1" | awk -F/ '{ print $(NF - 2) "/" $(NF - 1) "/" $NF }'
}

stack_file() {
  printf '%s/.jam-factory/stack.json\n' "$1"
}

# Writes the parent $1, the fork commit $2 and the sync point $3, if any, to the stack file.
write_stack() {
  case "$1" in
    *\"*) fail "The branch name $1 holds a quote" ;;
  esac

  dir="$root/.jam-factory"
  mkdir -p "$dir" || exit 1

  if [ ! -f "$dir/.gitignore" ]; then
    printf '*\n' >"$dir/.gitignore"
  fi

  sync_line=''

  if [ -n "$3" ]; then
    sync_line=$(printf ',\n  "syncPoint": "%s"' "$3")
  fi

  printf '{\n  "parent": "%s",\n  "fork": "%s"%s\n}\n' "$1" "$2" "$sync_line" >"$file.tmp" &&
    mv "$file.tmp" "$file"
}

# Prints the commit a child of the main branch $1 rebases onto: its upstream when that is ahead, else its tip.
main_target() {
  tip=$(commit "refs/heads/$1")
  upstream=$(commit "$1@{upstream}")

  if [ -n "$upstream" ] && is_ancestor "$tip" "$upstream"; then
    tip="$upstream"
  fi

  printf '%s\n' "$tip"
}

# Whether this branch starts from the target or from a later commit of its recorded parent $1.
in_step() {
  [ "$1" = "$recorded" ] || return 1
  [ "$target" = "$fork" ] && return

  is_ancestor "$target" "$fork" && is_ancestor "$fork" "refs/heads/$1"
}

# Sets `target`, the commit to rebase onto, and `state` for the parent $1.
resolve() {
  target=''

  if ! commit "refs/heads/$1" >/dev/null; then
    state=gone
    return
  fi

  if [ "$1" = "$main" ]; then
    target=$(main_target "$1")
  else
    target=$(hash_value "$(stack_file "$(worktree_of "$1")")" syncPoint)

    if [ -z "$target" ]; then
      state=unsynced
      return
    fi

    if ! is_ancestor "$target" "refs/heads/$1"; then
      state=rewritten
      return
    fi
  fi

  if in_step "$1"; then
    state=current
  elif [ "$1" = "$recorded" ] && is_ancestor "$target" "$fork"; then
    state=rebase
  elif is_ancestor "$target" HEAD; then
    state=record
  else
    state=rebase
  fi
}

# Reads the stack file. Without one, the parent is the main branch and the fork is the merge base with it.
load() {
  recorded=$(value "$file" parent)
  fork=$(hash_value "$file" fork)
  sync_point=$(hash_value "$file" syncPoint)

  if [ -z "$recorded" ]; then
    recorded="$main"
  fi

  if [ -z "$fork" ] && [ -n "$recorded" ]; then
    fork=$(git merge-base "refs/heads/$recorded" HEAD 2>/dev/null)
  fi
}

show() {
  load
  parent="${1:-$recorded}"

  if [ -z "$parent" ]; then
    fail 'The main checkout is on no branch. Name the parent.'
  fi

  resolve "$parent"

  fork_in_history=no

  if [ -n "$fork" ] && is_ancestor "$fork" HEAD; then
    fork_in_history=yes
  fi

  printf 'branch: %s\n' "$branch"
  printf 'recorded parent: %s\n' "$recorded"
  printf 'parent: %s\n' "$parent"
  printf 'parent worktree: %s\n' "$(worktree_of "$parent")"
  printf 'main branch: %s\n' "$main"
  printf 'fork: %s\n' "$fork"
  printf 'fork in history: %s\n' "$fork_in_history"
  printf 'target: %s\n' "$target"
  printf 'state: %s\n' "$state"
}

sync() {
  if [ -z "$branch" ]; then
    fail 'HEAD is detached. Switch to a branch first.'
  fi

  if [ "$branch" = "$main" ]; then
    fail "$branch is the branch of the main checkout. Its children rebase onto its tip, so it needs no sync."
  fi

  load

  if [ -z "$recorded" ] || [ -z "$fork" ]; then
    fail 'Cannot find the parent of this branch.'
  fi

  head=$(commit HEAD)
  write_stack "$recorded" "$fork" "$head" || fail "Cannot write $file"

  printf 'branch: %s\n' "$branch"
  printf 'previous sync point: %s\n' "${sync_point:-none}"
  printf 'sync point: %s\n' "$head"

  git worktree list --porcelain | sed -n 's/^worktree //p' | while IFS= read -r path; do
    if [ "$path" != "$root" ] && [ "$(value "$(stack_file "$path")" parent)" = "$branch" ]; then
      printf 'child: %s\n' "$path"
      printf 'session: %s\n' "$(session_name "$path")"
    fi
  done
}

set_parent() {
  if [ -z "$1" ] || ! commit "refs/heads/$1" >/dev/null; then
    fail "There is no local branch $1"
  fi

  new_fork=$(commit "$2") || fail "There is no commit $2"

  write_stack "$1" "$new_fork" "$(hash_value "$file" syncPoint)" || fail "Cannot write $file"
}

# Prints one line per stack problem of this worktree.
hook() {
  if [ ! -f "$file" ] || [ -z "$branch" ]; then
    return
  fi

  load

  once='Tell the user, unless you already did.'

  if [ -n "$sync_point" ] && ! is_ancestor "$sync_point" HEAD; then
    printf 'Stack: %s was rewritten after its last sync, so its child worktrees cannot rebase. %s They can run /jam:sync here.\n' \
      "$branch" "$once"
  fi

  if [ "$recorded" = "$main" ]; then
    return
  fi

  resolve "$recorded"

  case "$state" in
    rebase | record)
      printf 'Stack: the parent %s has a new sync point, %s. This branch still starts from %s. %s Offer to run /jam:rebase, and run it only after their OK.\n' \
        "$recorded" "$(short "$target")" "$(short "$fork")" "$once"
      ;;
    rewritten)
      printf 'Stack: the parent %s was rewritten after its last sync. %s They must run /jam:sync in %s before this branch can rebase.\n' \
        "$recorded" "$once" "$(worktree_of "$recorded")"
      ;;
    gone)
      printf 'Stack: the parent %s no longer exists. %s Offer to run /jam:rebase, which can move this branch onto %s, and run it only after their OK.\n' \
        "$recorded" "$once" "$main"
      ;;
  esac
}

if [ "$1" = hook ]; then
  exec 2>/dev/null
fi

root=$(git rev-parse --show-toplevel)

if [ -z "$root" ]; then
  [ "$1" = hook ] && exit 0
  exit 1
fi

file=$(stack_file "$root")
branch=$(git symbolic-ref --quiet --short HEAD)
main=$(main_branch)

case "$1" in
  show) show "$2" ;;
  sync) sync ;;
  set) set_parent "$2" "$3" ;;
  hook)
    hook
    exit 0
    ;;
  *) fail 'Usage: stack.sh show [parent] | sync | set <parent> <fork> | hook' ;;
esac
