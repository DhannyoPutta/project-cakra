-- Is there anything with fewer than 10 cups left?
SELECT count(*) > 0 AS is_low
FROM stock
WHERE cups_left < 10
