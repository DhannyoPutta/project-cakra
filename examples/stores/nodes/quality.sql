SELECT replace(file, '.csv', '') AS shop, received, received - kept AS left_out
FROM reports
ORDER BY left_out DESC, shop
