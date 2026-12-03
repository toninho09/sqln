PRAGMA foreign_keys=ON;
CREATE TABLE customers(id INTEGER PRIMARY KEY, name TEXT NOT NULL, city TEXT, email TEXT);
CREATE TABLE products(id INTEGER PRIMARY KEY, name TEXT NOT NULL, price REAL NOT NULL);
CREATE TABLE orders(id INTEGER PRIMARY KEY, customer_id INTEGER NOT NULL REFERENCES customers(id), product_id INTEGER NOT NULL REFERENCES products(id), quantity INTEGER NOT NULL, total REAL NOT NULL, status TEXT NOT NULL, created_at TEXT NOT NULL);
INSERT INTO customers VALUES(1,'Alex Morgan','London','alex@example.com'),(2,'Sam Rivera','Lisbon','sam@example.com'),(3,'Taylor Chen','Toronto',NULL),(4,'Robin Patel','Sydney','robin@example.com'),(5,'Casey Silva','Porto','casey@example.com'),(6,'Jordan Kim','Seoul',NULL);
INSERT INTO products VALUES(1,'Keyboard',89),(2,'Notebook',12.5),(3,'Monitor stand',64),(4,'Desk lamp',45);
INSERT INTO orders VALUES(1001,1,1,2,178,'paid','2026-11-02'),(1002,2,4,1,45,'paid','2026-11-03'),(1003,3,3,3,192,'shipped','2026-11-05'),(1004,4,2,4,50,'pending','2026-11-07'),(1005,5,1,1,89,'paid','2026-11-08'),(1006,4,4,2,90,'shipped','2026-11-09'),(1007,1,3,1,64,'paid','2026-11-12'),(1008,3,2,6,75,'paid','2026-11-15'),(1009,6,2,2,25,'cancelled','2026-11-18'),(1010,5,4,2,90,'paid','2026-11-20'),(1011,4,1,1,89,'shipped','2026-11-21'),(1012,6,3,1,64,'paid','2026-11-24'),(1013,2,2,3,37.5,'pending','2026-11-27'),(1014,2,3,2,128,'paid','2026-11-29');
