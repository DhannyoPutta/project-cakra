SELECT sample, kept, round(100.0 * kept / reads, 1) AS percent_kept
FROM counts
ORDER BY sample
