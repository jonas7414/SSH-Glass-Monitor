export LC_ALL=C
test -r /proc/stat || exit 1
boot=
while IFS= read -r tick; do
  awk '/^cpu /{printf "C %.0f %.0f\n",$2+$3+$4+$5+$6+$7+$8+$9,$5+$6;exit}' /proc/stat
  awk '/^MemTotal:/{t=$2}/^MemAvailable:/{a=$2} END{if(t&&a)print "M",t,a}' /proc/meminfo
  awk -F '[: ]+' '/:/ && $0 !~ /^[ ]*lo:/{sub(/^[ ]*/,""); r+=$2;s+=$10} END{printf "N %.0f %.0f\n",r,s}' /proc/net/dev
  awk '{print "T",$1}' /proc/uptime
  case "$tick" in
    *b*)
      if [ -z "$boot" ]; then
        epoch=$(awk '$1=="btime"{print $2;exit}' /proc/stat)
        boot=$(date -d "@$epoch" '+%Y-%m-%d %H:%M %z' 2>/dev/null) || boot=-
      fi
      printf 'B %s\n' "$boot";;
  esac
  case "$tick" in
    *l*)
      if read -r one five fifteen rest < /proc/loadavg; then
        printf 'L %s %s %s\n' "$one" "$five" "$fifteen"
      fi;;
  esac
  case "$tick" in
    *u*)
      # Keep one row per login, omitting the tty. Bound the payload while
      # counting all accounts, including those beyond the detail limit.
      if logins=$(LC_ALL=C.UTF-8 who 2>/dev/null); then
        printf '%s\n' "$logins" | awk 'NF>=2 {
          if (!seen[$1]++) users++
          if (++sessions<=128 && length($1)<=128) {
            name=$1
            sub(/^[[:space:]]*[^[:space:]]+[[:space:]]+[^[:space:]]+[[:space:]]*/, "")
            print "A",name,substr($0,1,512)
          }
        } END {print "U",users+0,sessions+0}'
      fi;;
  esac
  df -P -k | awk 'NR>1 && ($1 ~ /^\/dev\// || $6=="/"){
    path=$0
    for(i=1;i<=5;i++) sub(/^[[:space:]]*[^[:space:]]+[[:space:]]+/, "", path)
    print "D",$5,$2,$3,$4,path
  }'
  echo END || exit 1
done
