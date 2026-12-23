# The average length of all reads, as a whole number.
set -eu
awk 'FNR % 4 == 2 { total += length($0); count++ } END { print int(total / count) }' "$1"/*.fastq
