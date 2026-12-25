# later.sh "WORDS OF THE COMMANDS THAT GO LATER" "WORDS OF THE COMMANDS THAT GO BEFORE THEM": takes the tickets of the first out
# of the queue of `heavy` and puts them back, at their old place, when none of the second waits any more. Nothing is stopped.
Q=~/.cache/bidcad/slots/queue; out=()
c(){ cat /proc/${1##*.}/cmdline 2>/dev/null | tr "\0" " "; }
for f in "$Q"/*; do c "$f" | grep -qE "$1" && { out+=("${f##*/}"); rm -f "$f"; echo "later: $(c "$f" | cut -c1-110)"; }; done
[ ${#out[@]} -gt 0 ] || exit 0
back(){ for t in "${out[@]}"; do kill -0 "${t##*.}" 2>/dev/null && : > "$Q/$t"; done; }; trap back EXIT
while :; do n=0; for f in "$Q"/*; do c "$f" | grep -qE "$2" && n=1; done; [ $n = 0 ] && break; sleep 5; done; echo "back in the queue"
