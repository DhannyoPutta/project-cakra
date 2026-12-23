SELECT
    shop_id,
    toDate(ordered_at) AS day,
    sum(amount) AS takings
FROM orders
WHERE status = 'paid' AND ordered_at >= '2026-12-01'
GROUP BY shop_id, day
