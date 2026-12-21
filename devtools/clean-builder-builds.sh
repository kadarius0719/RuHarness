#!/bin/bash
# Deletes builders' build folders, and nothing else. From the repository's top folder:
#   devtools/clean-builder-builds.sh                       list what would go; deletes nothing
#   devtools/clean-builder-builds.sh --delete              delete every builder's build folder
#   devtools/clean-builder-builds.sh --delete agent-a1b2   only the builders named
#
# A builder is a subagent that worked in its own copy of the project: a folder
# `.claude/worktrees/agent-<id>` in the main checkout. Its `target` folder is what a build
# leaves, 4 to 27 GB each (235 GB in 45 folders by 2026-12-21, on a disk with 65 GB free).
# The person's standing yes (2026-12-21) covers exactly this folder, once the builder's
# work is on main and the gate has passed; everything else is asked first.
#
# A folder is deleted only when every one of these holds, and `rm` is handed one exact
# path at a time, never a wildcard:
#   - the builder's name is `agent-` followed by letters a to f and digits, nothing else;
#   - its folder and its `target` are real folders, not links, and `target`'s real path is
#     exactly <main checkout>/.claude/worktrees/<name>/target;
#   - the folder is a checkout of this repository (git says so);
#   - git ignores `target` there and tracks no file in it;
#   - no program is running out of that `target`.
# Anything that fails a check is named with the reason and left as it is.
# Exit status: 0 when nothing was refused, 1 when something was, 2 when it could not start.
set -u

mode=list
if [ "${1:-}" = "--delete" ]; then mode=delete; shift; fi
case "${1:-}" in -*) echo "unknown option: $1 (the only one is --delete)"; exit 2;; esac

here=$(cd "$(dirname "$0")/.." && pwd -P) || exit 2
common=$(git -C "$here" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)
case "$common" in
  /*/.git) ;;
  *) echo "cannot tell where the main checkout is (git said: '$common')"; exit 2;;
esac
trees="${common%/.git}/.claude/worktrees"
if [ ! -d "$trees" ] || [ -L "$trees" ]; then echo "no builders' folder at $trees: nothing to do"; exit 0; fi
trees=$(cd "$trees" && pwd -P) || exit 2

if [ $# -gt 0 ]; then
  names=("$@")
else
  names=()
  for d in "$trees"/agent-*; do
    [ -d "$d" ] && names+=("$(basename "$d")")
  done
fi
if [ ${#names[@]} -eq 0 ]; then echo "no builder folders under $trees"; exit 0; fi

name_shape='^agent-[0-9a-f]+$'
total=0; count=0; refused=0
refuse() { echo "LEFT AS IT IS ($1): $2"; refused=$((refused+1)); }

for name in "${names[@]}"; do
  if ! [[ "$name" =~ $name_shape ]]; then refuse "not a builder's name" "$name"; continue; fi
  d="$trees/$name"; t="$d/target"
  if [ ! -e "$d" ]; then refuse "no such builder" "$d"; continue; fi
  [ -e "$t" ] || [ -L "$t" ] || continue            # already clean: nothing to say
  if [ -L "$d" ] || [ -L "$t" ]; then refuse "a link, not a folder" "$t"; continue; fi
  if [ ! -d "$t" ]; then refuse "not a folder" "$t"; continue; fi
  if [ "$(cd "$t" && pwd -P)" != "$trees/$name/target" ]; then refuse "its real path is elsewhere" "$t"; continue; fi
  if [ "$(git -C "$d" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" != "$common" ]; then
    refuse "not a checkout of this repository" "$d"; continue
  fi
  if ! git -C "$d" check-ignore -q target; then refuse "git does not ignore it" "$t"; continue; fi
  if [ -n "$(git -C "$d" ls-files -- target | head -1)" ]; then refuse "holds files git tracks" "$t"; continue; fi
  if pgrep -f -- "$t/" >/dev/null 2>&1; then refuse "a program is running out of it" "$t"; continue; fi

  kb=$(du -sk "$t" 2>/dev/null | cut -f1); kb=${kb:-0}
  size=$(echo "scale=1; $kb/1048576" | bc)
  if [ "$mode" = delete ]; then
    /bin/rm -rf -- "$t"
    if [ -e "$t" ]; then refuse "rm could not remove all of it" "$t"; continue; fi
    echo "deleted  ${size} GB  $t"
  else
    echo "would delete  ${size} GB  $t"
  fi
  total=$((total+kb)); count=$((count+1))
done

sum=$(echo "scale=1; $total/1048576" | bc)
if [ "$mode" = delete ]; then
  echo "deleted $count build folders, ${sum} GB; left as it is: $refused"
else
  echo "$count build folders, ${sum} GB, would go with --delete; would be left as it is: $refused"
fi
[ "$refused" -eq 0 ]
