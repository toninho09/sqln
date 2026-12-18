-- The demo database of `sqln --demo`: a small shop with foreign keys and one year of
-- orders. The values come from fixed formulas, so each new file has the same rows.
PRAGMA foreign_keys = ON;

CREATE TABLE customers (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    city TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE products (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    category TEXT NOT NULL,
    price REAL NOT NULL
);

CREATE TABLE orders (
    id INTEGER PRIMARY KEY,
    customer_id INTEGER NOT NULL REFERENCES customers(id),
    ordered_at TEXT NOT NULL,
    status TEXT NOT NULL
);

CREATE TABLE order_items (
    order_id INTEGER NOT NULL REFERENCES orders(id),
    product_id INTEGER NOT NULL REFERENCES products(id),
    quantity INTEGER NOT NULL,
    PRIMARY KEY (order_id, product_id)
);

CREATE INDEX orders_customer ON orders(customer_id);
CREATE INDEX order_items_product ON order_items(product_id);

INSERT INTO products (id, name, category, price) VALUES
    (1, 'Coffee beans', 'Food', 12.5),
    (2, 'Green tea', 'Food', 7.9),
    (3, 'Dark chocolate', 'Food', 4.2),
    (4, 'Mug', 'Kitchen', 9.0),
    (5, 'French press', 'Kitchen', 29.9),
    (6, 'Kettle', 'Kitchen', 45.0),
    (7, 'Notebook', 'Office', 6.5),
    (8, 'Pen set', 'Office', 11.0),
    (9, 'Desk lamp', 'Office', 38.0),
    (10, 'Backpack', 'Travel', 59.0),
    (11, 'Water bottle', 'Travel', 15.0),
    (12, 'Headphones', 'Travel', 79.0);

WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 200)
INSERT INTO customers (id, name, city, created_at)
SELECT
    i,
    (SELECT value FROM json_each('["Ana","Bruno","Carla","Diego","Elena","Felipe","Gina","Hugo","Iris","João"]') WHERE key = i % 10)
        || ' ' ||
    (SELECT value FROM json_each('["Silva","Costa","Souza","Lima","Rocha","Alves","Pereira","Gomes"]') WHERE key = (i * 7) % 8),
    (SELECT value FROM json_each('["São Paulo","Lisboa","Porto","Recife","Curitiba","Madrid"]') WHERE key = (i * 3) % 6),
    date('2025-01-01', '+' || ((i * 37) % 365) || ' days')
FROM n;

WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
INSERT INTO orders (id, customer_id, ordered_at, status)
SELECT
    i,
    1 + (i * 61) % 200,
    datetime('2026-01-01', '+' || ((i * 365) / 2000) || ' days', '+' || ((i * 97) % 86400) || ' seconds'),
    CASE WHEN i % 23 = 0 THEN 'cancelled' WHEN i > 1940 THEN 'open' ELSE 'shipped' END
FROM n;

WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000),
lines(k) AS (VALUES (0), (1), (2))
INSERT INTO order_items (order_id, product_id, quantity)
SELECT i, 1 + (i * 5 + k * 7) % 12, 1 + (i + k) % 4
FROM n, lines
WHERE k <= i % 3;
