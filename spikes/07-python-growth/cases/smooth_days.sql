SELECT date_trunc('hour', sold_at) AS hour, sum(quantity * price) AS revenue
FROM sales
GROUP BY ALL
ORDER BY hour
