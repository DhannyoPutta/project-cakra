# Counts each letter in the clean reads.
set -eu
echo "sample,base,count"
for file in "$1"/*.fastq; do
  awk 'NR % 4 == 2' "$file" | fold -w 1 | sort | uniq -c | awk -v sample="$(basename "$file" .fastq)" '{ print sample "," $2 "," $1 }'
done
