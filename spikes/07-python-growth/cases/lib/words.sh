echo "word,times"
tr -cs 'a-z' '\n' | sort | uniq -c | sort -rn | awk '$2 != "" { print $2 "," $1 }'
