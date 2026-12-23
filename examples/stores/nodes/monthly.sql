SELECT
  replace(file, '.csv', '') AS shop,
  strftime(date, '%Y-%m') AS month,
  sum(amount) AS total
FROM sales
GROUP BY ALL
ORDER BY shop, month
