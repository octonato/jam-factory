#!/bin/sh
# Waits for new commits on a PR that jam-factory-server watches, and prints one line:
# `pushed <sha>`, `ended` or `unavailable <reason>`.
#
# Usage: wait-for-push.sh <worktree> <pr> <reviewed sha> [ignored sha]
#
# JAM_WAIT_INTERVAL sets the seconds between two calls.
# JAM_WAIT_LIMIT sets the seconds of failed calls in a row before it gives up.

if [ $# -lt 3 ] || [ $# -gt 4 ]; then
  echo "usage: wait-for-push.sh <worktree> <pr> <reviewed sha> [ignored sha]" >&2
  exit 1
fi

worktree="$1"
pr="$2"
reviewed="$3"
ignored="$4"

interval="${JAM_WAIT_INTERVAL:-30}"
limit="${JAM_WAIT_LIMIT:-600}"

# Prints the host name in JAM_FACTORY_MCP_URL, or 127.0.0.1 when it names none or localhost.
server_host() {
  authority="${JAM_FACTORY_MCP_URL#*://}"
  authority="${authority%%/*}"
  name="${authority%%:*}"

  case "$name" in
    '' | localhost) echo 127.0.0.1 ;;
    *) printf '%s\n' "$name" ;;
  esac
}

# Prints the port of jam-factory-server.
server_port() {
  if [ -n "$JAM_FACTORY_PORT" ]; then
    printf '%s\n' "$JAM_FACTORY_PORT"
    return
  fi

  configured=$(sed -n 's/.*"port"[[:space:]]*:[[:space:]]*\([0-9][0-9]*\).*/\1/p' "$HOME/.jam-factory/config.json" 2>/dev/null)
  printf '%s\n' "${configured:-8731}"
}

# Prints $1 with each byte percent-encoded.
percent_encode() {
  printf '%s' "$1" | od -An -v -tx1 | tr -d ' \n' | sed 's/../%&/g'
}

# Prints the body of the watch reply, a space and the HTTP status.
fetch_watch() {
  curl -s -G --noproxy '*' --max-time 10 -w ' %{http_code}' \
    --data "path=$encoded_worktree" --data-urlencode "number=$pr" \
    "http://$host:$port/api/watch"
}

# Whether the reviewed commit holds the commit $1.
is_reviewed() {
  git -C "$worktree" merge-base --is-ancestor "$1" "$reviewed" 2>/dev/null
}

# Prints the result and exits when the watch reply $1 ends the wait.
check_reply() {
  ended=$(printf '%s\n' "$1" | sed -n 's/.*"ended"[[:space:]]*:[[:space:]]*true.*/true/p')
  head=$(printf '%s\n' "$1" | sed -n 's/.*"head"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')

  if [ -n "$ended" ]; then
    echo ended
    exit 0
  fi

  case "$head" in
    '' | "$reviewed" | "$ignored") return ;;
  esac

  if ! is_reviewed "$head"; then
    printf 'pushed %s\n' "$head"
    exit 0
  fi
}

# Records a failed call with the reason $1, and gives up when the calls failed for too long.
check_failure() {
  now=$(date +%s)
  failing_since="${failing_since:-$now}"

  if [ $((now - failing_since)) -ge "$limit" ]; then
    printf 'unavailable %s\n' "$1"
    exit 0
  fi
}

host=$(server_host)
port=$(server_port)
encoded_worktree=$(percent_encode "$worktree")
failing_since=''

while :; do
  if reply=$(fetch_watch); then
    status="${reply##* }"
  else
    status=none
  fi

  case "$status" in
    200)
      failing_since=''
      check_reply "$reply"
      ;;
    403) check_failure "the server refuses the host $host: add it to allowedHosts and restart jam-factory-server" ;;
    404) check_failure "the board has no watch for PR $pr" ;;
    none) check_failure "jam-factory-server does not answer on $host:$port" ;;
    *) check_failure "the server replied $status" ;;
  esac

  sleep "$interval"
done
