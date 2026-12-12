#!/bin/sh
# Writes the agent state of a Claude session to {worktree}/.jam-factory/agents/{session_id}.json.
# Usage: agent-state.sh <idle|working|blocked|done|tool|end>, with the hook input JSON on stdin.

exec >/dev/null 2>&1

LC_ALL=C
export LC_ALL

state="$1"
input=$(cat)

# Prints the value of the first string key $1 in the hook input.
field() {
  printf '%s\n' "$input" |
    grep -o "\"$1\"[[:space:]]*:[[:space:]]*\"[^\"]*\"" |
    head -n 1 |
    sed 's/.*"\([^"]*\)"$/\1/'
}

session_id=$(field session_id)

case "$session_id" in
  '' | *[!A-Za-z0-9-]*) exit 0 ;;
esac

tool_use_id=$(field tool_use_id)

case "$tool_use_id" in
  *[!A-Za-z0-9_-]*) tool_use_id='' ;;
esac

root=$(git rev-parse --show-toplevel) || exit 0

dir="$root/.jam-factory"
file="$dir/agents/$session_id.json"

case "$state" in
  idle | working | blocked | done | tool) ;;
  end)
    rm -f "$file"
    exit 0
    ;;
  *) exit 0 ;;
esac

# Prints the value of the string key $1 in the state file.
stored() {
  sed -n "s/.*\"$1\"[[:space:]]*:[[:space:]]*\"\([^\"]*\)\".*/\1/p" "$file"
}

previous=$(stored state)
tool=$(stored tool)

case "$tool" in
  *[!A-Za-z0-9_-]*) tool='' ;;
esac

case "$state" in
  tool)
    # PreToolUse records its tool and keeps the state, unless the state is blocked.
    case "$previous" in
      idle | working | done) ;;
      *) exit 0 ;;
    esac

    # Leaves AskUserQuestion to its own `blocked` hook.
    if [ "$(field tool_name)" = AskUserQuestion ]; then
      exit 0
    fi

    state="$previous"
    tool="$tool_use_id"
    ;;
  blocked)
    # AskUserQuestion records its tool, and Notification keeps the recorded tool.
    if [ -n "$tool_use_id" ]; then
      tool="$tool_use_id"
    fi
    ;;
  working)
    # UserPromptSubmit clears the tool, and PostToolUse keeps a state blocked by another tool.
    if [ -z "$tool_use_id" ]; then
      tool=''
    elif [ "$previous" = blocked ] && [ "$tool_use_id" != "$tool" ]; then
      exit 0
    fi
    ;;
  *) tool='' ;;
esac

mkdir -p "$dir/agents" || exit 0

if [ ! -f "$dir/.gitignore" ]; then
  printf '*\n' >"$dir/.gitignore"
fi

now=$(date -u +%Y-%m-%dT%H:%M:%SZ)

started=$(stored started)

case "$started" in
  [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z) ;;
  *) started="$now" ;;
esac

tool_key=''

if [ -n "$tool" ]; then
  tool_key=",\"tool\":\"$tool\""
fi

tmp="$file.tmp.$$"

if printf '{"state":"%s","started":"%s","updated":"%s"%s}\n' "$state" "$started" "$now" "$tool_key" >"$tmp"; then
  mv -f "$tmp" "$file" || rm -f "$tmp"
else
  rm -f "$tmp"
fi

exit 0
