export LC_ALL=C
test -r /proc/stat || exit 1
boot=
hz=
pagesize=
while IFS= read -r tick; do
  case "$tick" in
    pc|pm)
      # Only the two explicit hover requests ever enumerate processes. Read
      # comm, not cmdline. Keep both snapshots and the ranking on this host.
      if [ "$tick" = pc ]; then
        [ -n "$hz" ] || hz=$(getconf CLK_TCK 2>/dev/null)
      else
        [ -n "$pagesize" ] || pagesize=$(getconf PAGESIZE 2>/dev/null)
      fi
      printf '%s\n' /proc/[0-9]*/stat | awk -v cpu="$tick" -v hz="$hz" -v page="$pagesize" '
        function seconds(    line) {
          getline line < "/proc/uptime"; close("/proc/uptime")
          return line+0
        }
        function readstat(path,    line,tail) {
          if ((getline line < path)<=0) {close(path); return 0}
          close(path)
          # comm may contain spaces and parentheses. After the last ") "
          # field 3 (state) becomes index 1, starttime 20, and RSS 22.
          tail=line
          if (!sub(/^.*\) /,"",tail) || tail ~ /^[ZX] / || split(tail,f," ")<22) return 0
          pid=line+0
          name=substr(line,index(line,"(")+1,length(line)-length(tail)-index(line,"(")-2)
          gsub(/[[:cntrl:]]/,"?",name)
          return pid>0 && pid!=self && length(name)>0
        }
        function rank(value,    i,j) {
          for (i=1;i<=5;i++) {
            if (ids[i] && (scores[i]>value || (scores[i]==value && ids[i]<pid))) continue
            for (j=5;j>i;j--) {
              scores[j]=scores[j-1]; ids[j]=ids[j-1]; names[j]=names[j-1]
            }
            scores[i]=value; ids[i]=pid; names[i]=name
            break
          }
        }
        BEGIN {
          getline me < "/proc/self/stat"; close("/proc/self/stat"); self=me+0
          if (cpu=="pc") start=seconds()
          else {
            getline memory < "/proc/meminfo"; close("/proc/meminfo")
            split(memory,m," "); total=m[2]*1024
          }
        }
        readstat($0) {
          if (cpu=="pc") {
            paths[++count]=$0; born[count]=f[20]; ticks[count]=f[12]+f[13]
          } else if (f[22]>0 && total>0 && page>0) rank(f[22]*page*100/total)
        }
        END {
          if (cpu=="pc") {
            if (!count || hz<=0 || system("sleep 0.25")!=0) exit
            elapsed=(seconds()-start)*hz
            if (elapsed<=0) exit
            for (k=1;k<=count;k++) if (readstat(paths[k]) && born[k]==f[20]) {
              delta=f[12]+f[13]-ticks[k]
              if (delta>=0) rank(100*delta/elapsed)
            }
          }
          for (k=1;k<=5 && ids[k];k++) printf "P %d %.6f %s\n",ids[k],scores[k],names[k]
        }' 2>/dev/null
      echo END || exit 1
      continue;;
  esac
  # One awk process reads the kernel counters while df enumerates mounts.
  # Redirected getline leaves NR and the field separator for df untouched.
  df -P -k | awk '
  BEGIN {
    if ((getline < "/proc/stat")>0 && $1=="cpu" && NF>=9)
      printf "C %.0f %.0f\n",$2+$3+$4+$5+$6+$7+$8+$9,$5+$6
    close("/proc/stat")
    while ((getline < "/proc/meminfo")>0) {
      if ($1=="MemTotal:") total=$2
      if ($1=="MemAvailable:") avail=$2
      if (total && avail!="") break
    }
    close("/proc/meminfo")
    if (total && avail!="") print "M",total,avail
    while ((getline < "/proc/net/dev")>0) {
      if (!index($0,":") || $0 ~ /^[[:space:]]*lo:/) continue
      sub(/^[[:space:]]*[^:]+:[[:space:]]*/, "")
      if (NF>=9) {rx+=$1; tx+=$9}
    }
    close("/proc/net/dev")
    printf "N %.0f %.0f\n",rx,tx
    if ((getline < "/proc/uptime")>0) print "T",$1
    close("/proc/uptime")
  }
  NR>1 && ($1 ~ /^\/dev\// || $6=="/"){
    path=$0
    for(i=1;i<=5;i++) sub(/^[[:space:]]*[^[:space:]]+[[:space:]]+/, "", path)
    print "D",$5,$2,$3,$4,path
  }'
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
  echo END || exit 1
done
