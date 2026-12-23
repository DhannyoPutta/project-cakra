# Keeps reads of at least $percent % of the typical length.
set -eu
raw=$1 typical=$2 percent=$3 clean=$4 report=$5
echo "sample,reads,kept" > "$report"
for file in "$raw"/*.fastq; do
  sample=$(basename "$file" .fastq)
  awk -v least=$((typical * percent / 100)) '
    { lines[NR % 4] = $0 }
    NR % 4 == 0 && length(lines[2]) >= least { print lines[1] "\n" lines[2] "\n" lines[3] "\n" lines[0] }
  ' "$file" > "$clean/$sample.fastq"
  echo "$sample,$(($(wc -l < "$file") / 4)),$(($(wc -l < "$clean/$sample.fastq") / 4))" >> "$report"
done
