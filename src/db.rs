use sqlx::{PgPool, postgres::PgPoolOptions};
use anyhow::Result;

pub async fn create_pool(database_url: &str) -> Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(database_url)
        .await?;
    Ok(pool)
}

pub async fn run_migrations(pool: &PgPool) -> Result<()> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS categories (
            id BIGSERIAL PRIMARY KEY,
            name VARCHAR(255) NOT NULL,
            slug VARCHAR(255) NOT NULL UNIQUE,
            description TEXT,
            parent_id BIGINT REFERENCES categories(id) ON DELETE SET NULL,
            position INT NOT NULL DEFAULT 0,
            created_at TIMESTAMP NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS products (
            id BIGSERIAL PRIMARY KEY,
            name VARCHAR(255) NOT NULL,
            slug VARCHAR(255) NOT NULL UNIQUE,
            description TEXT,
            price FLOAT8 NOT NULL,
            compare_at_price FLOAT8,
            stock_quantity BIGINT NOT NULL DEFAULT 0,
            category_id BIGINT REFERENCES categories(id) ON DELETE SET NULL,
            images TEXT NOT NULL DEFAULT '[]',
            attributes TEXT NOT NULL DEFAULT '{}',
            featured BOOLEAN NOT NULL DEFAULT FALSE,
            active BOOLEAN NOT NULL DEFAULT TRUE,
            created_at TIMESTAMP NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMP NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS customers (
            id BIGSERIAL PRIMARY KEY,
            email VARCHAR(255) NOT NULL UNIQUE,
            password_hash TEXT NOT NULL,
            first_name VARCHAR(255) NOT NULL,
            last_name VARCHAR(255) NOT NULL,
            phone VARCHAR(50),
            created_at TIMESTAMP NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMP NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS addresses (
            id BIGSERIAL PRIMARY KEY,
            customer_id BIGINT NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
            address_type VARCHAR(50) NOT NULL DEFAULT 'shipping',
            first_name VARCHAR(255) NOT NULL,
            last_name VARCHAR(255) NOT NULL,
            address1 TEXT NOT NULL,
            address2 TEXT,
            city VARCHAR(255) NOT NULL,
            state VARCHAR(255) NOT NULL,
            postal_code VARCHAR(50) NOT NULL,
            country VARCHAR(100) NOT NULL,
            is_default BOOLEAN NOT NULL DEFAULT FALSE
        )
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS admins (
            id BIGSERIAL PRIMARY KEY,
            email VARCHAR(255) NOT NULL UNIQUE,
            password_hash TEXT NOT NULL,
            name VARCHAR(255) NOT NULL,
            created_at TIMESTAMP NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS orders (
            id BIGSERIAL PRIMARY KEY,
            customer_id BIGINT NOT NULL REFERENCES customers(id),
            status VARCHAR(50) NOT NULL DEFAULT 'pending',
            subtotal FLOAT8 NOT NULL DEFAULT 0,
            shipping_cost FLOAT8 NOT NULL DEFAULT 0,
            tax FLOAT8 NOT NULL DEFAULT 0,
            total FLOAT8 NOT NULL DEFAULT 0,
            shipping_address TEXT NOT NULL DEFAULT '{}',
            billing_address TEXT NOT NULL DEFAULT '{}',
            shipping_method TEXT NOT NULL DEFAULT '{}',
            payment_method TEXT NOT NULL DEFAULT '',
            items TEXT NOT NULL DEFAULT '[]',
            created_at TIMESTAMP NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMP NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(pool)
    .await?;

    // Add new columns to existing orders tables (idempotent)
    for sql in [
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS shipping_cost FLOAT8 NOT NULL DEFAULT 0",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS tax FLOAT8 NOT NULL DEFAULT 0",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS billing_address TEXT NOT NULL DEFAULT '{}'",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS shipping_method TEXT NOT NULL DEFAULT '{}'",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS payment_method TEXT NOT NULL DEFAULT ''",
    ] {
        sqlx::query(sql).execute(pool).await?;
    }

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS cart_items (
            id BIGSERIAL PRIMARY KEY,
            session_id VARCHAR(255) NOT NULL,
            product_id BIGINT NOT NULL REFERENCES products(id) ON DELETE CASCADE,
            quantity INT NOT NULL DEFAULT 1,
            created_at TIMESTAMP NOT NULL DEFAULT NOW(),
            UNIQUE(session_id, product_id)
        )
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS wishlist_items (
            id BIGSERIAL PRIMARY KEY,
            customer_id BIGINT NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
            product_id BIGINT NOT NULL REFERENCES products(id) ON DELETE CASCADE,
            created_at TIMESTAMP NOT NULL DEFAULT NOW(),
            UNIQUE(customer_id, product_id)
        )
        "#,
    )
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn seed_data(pool: &PgPool) -> Result<()> {
    let admin_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM admins")
        .fetch_one(pool)
        .await?;

    if admin_count.0 > 0 {
        tracing::info!("Database already seeded, skipping.");
        return Ok(());
    }

    tracing::info!("Seeding database...");

    let admin_hash = bcrypt::hash("password123", bcrypt::DEFAULT_COST)?;
    sqlx::query(
        "INSERT INTO admins (email, password_hash, name) VALUES ($1, $2, $3)"
    )
    .bind("admin@example.com")
    .bind(&admin_hash)
    .bind("Admin User")
    .execute(pool)
    .await?;

    let customer_hash = bcrypt::hash("password123", bcrypt::DEFAULT_COST)?;
    sqlx::query(
        "INSERT INTO customers (email, password_hash, first_name, last_name, phone) VALUES ($1, $2, $3, $4, $5)"
    )
    .bind("john@example.com")
    .bind(&customer_hash)
    .bind("John")
    .bind("Doe")
    .bind("+1-555-0100")
    .execute(pool)
    .await?;

    // Categories
    let electronics_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, position) VALUES ($1, $2, $3, $4) RETURNING id"
    )
    .bind("Electronics").bind("electronics").bind("Electronic devices and accessories").bind(1i64)
    .fetch_one(pool).await?;

    let clothing_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, position) VALUES ($1, $2, $3, $4) RETURNING id"
    )
    .bind("Clothing").bind("clothing").bind("Apparel and fashion").bind(2i64)
    .fetch_one(pool).await?;

    let home_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, position) VALUES ($1, $2, $3, $4) RETURNING id"
    )
    .bind("Home & Garden").bind("home-garden").bind("Home, garden, and outdoor products").bind(3i64)
    .fetch_one(pool).await?;

    let laptops_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, parent_id, position) VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind("Laptops").bind("laptops").bind("Laptop computers").bind(electronics_id).bind(1i64)
    .fetch_one(pool).await?;

    let phones_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, parent_id, position) VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind("Phones").bind("phones").bind("Smartphones and mobile phones").bind(electronics_id).bind(2i64)
    .fetch_one(pool).await?;

    let tablets_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, parent_id, position) VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind("Tablets").bind("tablets").bind("Tablet computers").bind(electronics_id).bind(3i64)
    .fetch_one(pool).await?;

    let audio_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, parent_id, position) VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind("Audio").bind("audio").bind("Headphones, speakers, and audio equipment").bind(electronics_id).bind(4i64)
    .fetch_one(pool).await?;

    let mens_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, parent_id, position) VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind("Men's").bind("mens").bind("Men's clothing and accessories").bind(clothing_id).bind(1i64)
    .fetch_one(pool).await?;

    let womens_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, parent_id, position) VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind("Women's").bind("womens").bind("Women's clothing and accessories").bind(clothing_id).bind(2i64)
    .fetch_one(pool).await?;

    let kids_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, parent_id, position) VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind("Kids'").bind("kids").bind("Children's clothing").bind(clothing_id).bind(3i64)
    .fetch_one(pool).await?;

    let furniture_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, parent_id, position) VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind("Furniture").bind("furniture").bind("Indoor and outdoor furniture").bind(home_id).bind(1i64)
    .fetch_one(pool).await?;

    let kitchen_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, parent_id, position) VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind("Kitchen").bind("kitchen").bind("Kitchen appliances and cookware").bind(home_id).bind(2i64)
    .fetch_one(pool).await?;

    let garden_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, parent_id, position) VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind("Garden Tools").bind("garden-tools").bind("Tools and equipment for gardening").bind(home_id).bind(3i64)
    .fetch_one(pool).await?;

    // Products
    let insert_product = "INSERT INTO products (name, slug, description, price, compare_at_price, stock_quantity, category_id, images, attributes, featured, active) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)";

    sqlx::query(insert_product)
        .bind("TechPro UltraBook X1").bind("techpro-ultrabook-x1")
        .bind("High-performance ultrabook with latest Intel processor and stunning display")
        .bind(1299.99f64).bind(1499.99f64).bind(25i64).bind(laptops_id)
        .bind(r#"["https://images.unsplash.com/photo-1496181133206-80ce9b88a853?w=800","https://images.unsplash.com/photo-1517336714731-489689fd1ca8?w=800"]"#)
        .bind(serde_json::json!({"brand":"TechPro","model":"UltraBook X1","processor":"Intel Core i7-13th Gen","ram":"16GB DDR5","storage":"512GB NVMe SSD","display":"15.6 inch FHD IPS","battery":"72Wh"}).to_string())
        .bind(true).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("MacBook Pro 14-inch M3").bind("macbook-pro-14-m3")
        .bind("Apple MacBook Pro with M3 Pro chip for professional workflows")
        .bind(1999.00f64).bind(2199.00f64).bind(15i64).bind(laptops_id)
        .bind(r#"["https://images.unsplash.com/photo-1517336714731-489689fd1ca8?w=800","https://images.unsplash.com/photo-1496181133206-80ce9b88a853?w=800"]"#)
        .bind(serde_json::json!({"brand":"MacBook","model":"Pro 14","processor":"Apple M3 Pro","ram":"18GB Unified Memory","storage":"512GB SSD","display":"14.2 inch Liquid Retina XDR","battery":"70Wh"}).to_string())
        .bind(true).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("Samsung Galaxy S24 Ultra").bind("samsung-galaxy-s24-ultra")
        .bind("The ultimate Galaxy experience with built-in S Pen and powerful AI features")
        .bind(1199.99f64).bind(1299.99f64).bind(40i64).bind(phones_id)
        .bind(r#"["https://images.unsplash.com/photo-1610945265064-0e34e5519bbf?w=800","https://images.unsplash.com/photo-1592750475338-74b7b21085ab?w=800"]"#)
        .bind(serde_json::json!({"brand":"Samsung","model":"Galaxy S24 Ultra","display":"6.8 inch Dynamic AMOLED 2X","processor":"Snapdragon 8 Gen 3","ram":"12GB","storage":["256GB","512GB","1TB"],"camera":"200MP main + 12MP ultrawide","battery":"5000mAh"}).to_string())
        .bind(true).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("iPhone 15 Pro").bind("iphone-15-pro")
        .bind("Apple iPhone 15 Pro with titanium design and Action button")
        .bind(999.00f64).bind(1099.00f64).bind(60i64).bind(phones_id)
        .bind(r#"["https://images.unsplash.com/photo-1592750475338-74b7b21085ab?w=800","https://images.unsplash.com/photo-1610945265064-0e34e5519bbf?w=800"]"#)
        .bind(serde_json::json!({"brand":"Apple","model":"iPhone 15 Pro","display":"6.1 inch Super Retina XDR","processor":"A17 Pro","storage":["128GB","256GB","512GB","1TB"],"camera":"48MP main + 12MP ultrawide + 12MP telephoto","battery":"3274mAh"}).to_string())
        .bind(true).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("iPad Pro 12.9-inch M2").bind("ipad-pro-129-m2")
        .bind("The ultimate iPad experience with M2 chip and stunning Liquid Retina XDR display")
        .bind(1099.00f64).bind(1199.00f64).bind(30i64).bind(tablets_id)
        .bind(r#"["https://images.unsplash.com/photo-1544244015-0df4b3ffc6b0?w=800","https://images.unsplash.com/photo-1505740420928-5e560c06d30e?w=800"]"#)
        .bind(serde_json::json!({"brand":"Apple","model":"iPad Pro 12.9","display":"12.9 inch Liquid Retina XDR","processor":"Apple M2","storage":["128GB","256GB","512GB","1TB","2TB"],"connectivity":["Wi-Fi","Cellular"]}).to_string())
        .bind(false).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("Sony WH-1000XM5 Wireless Headphones").bind("sony-wh-1000xm5")
        .bind("Industry-leading noise canceling headphones with 30-hour battery life")
        .bind(349.99f64).bind(399.99f64).bind(55i64).bind(audio_id)
        .bind(r#"["https://images.unsplash.com/photo-1505740420928-5e560c06d30e?w=800","https://images.unsplash.com/photo-1608043152269-423dbba4e7e1?w=800"]"#)
        .bind(serde_json::json!({"brand":"Sony","model":"WH-1000XM5","noise_cancellation":"Industry-leading ANC","battery_life":"30 hours","connectivity":"Bluetooth 5.2","color":["Black","Silver"]}).to_string())
        .bind(true).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("Nike Classic Cotton T-Shirt").bind("nike-classic-cotton-tshirt")
        .bind("Everyday essential t-shirt in soft, breathable cotton")
        .bind(29.99f64).bind(39.99f64).bind(200i64).bind(mens_id)
        .bind(r#"["https://images.unsplash.com/photo-1521572163474-6864f9cf17ab?w=800","https://images.unsplash.com/photo-1542272454315-4c01d7abdf4a?w=800"]"#)
        .bind(serde_json::json!({"brand":"Nike","material":"100% Cotton","size":["XS","S","M","L","XL","XXL"],"color":["White","Black","Navy","Gray","Red"]}).to_string())
        .bind(false).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("Levi's 501 Original Jeans").bind("levis-501-original-jeans")
        .bind("The original blue jean since 1873. Straight fit with button fly.")
        .bind(69.99f64).bind(89.99f64).bind(120i64).bind(mens_id)
        .bind(r#"["https://images.unsplash.com/photo-1542272454315-4c01d7abdf4a?w=800","https://images.unsplash.com/photo-1515372039744-b8f02a3ae446?w=800"]"#)
        .bind(serde_json::json!({"brand":"Levi's","model":"501 Original","material":"100% Cotton Denim","size":["28x30","30x30","32x30","34x30","36x32"],"color":["Dark Blue","Light Blue","Black"]}).to_string())
        .bind(false).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("Zara Floral Midi Wrap Dress").bind("zara-floral-midi-wrap-dress")
        .bind("Elegant midi wrap dress with floral print, perfect for any occasion")
        .bind(79.99f64).bind(99.99f64).bind(85i64).bind(womens_id)
        .bind(r#"["https://images.unsplash.com/photo-1515372039744-b8f02a3ae446?w=800","https://images.unsplash.com/photo-1545291730-faff8ca1d4b0?w=800"]"#)
        .bind(serde_json::json!({"brand":"Zara","material":"95% Polyester, 5% Elastane","size":["XS","S","M","L","XL"],"color":["Floral","Solid Black","Navy Blue","Emerald Green"],"style":"Midi wrap dress"}).to_string())
        .bind(true).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("Patagonia Kids' Fleece Jacket").bind("patagonia-kids-fleece-jacket")
        .bind("Warm and cozy fleece jacket made from recycled materials, great for outdoor adventures")
        .bind(89.00f64).bind(110.00f64).bind(60i64).bind(kids_id)
        .bind(r#"["https://images.unsplash.com/photo-1545291730-faff8ca1d4b0?w=800","https://images.unsplash.com/photo-1521572163474-6864f9cf17ab?w=800"]"#)
        .bind(serde_json::json!({"brand":"Patagonia","material":"Recycled Polyester","size":["4T","5T","6","7","8","10","12","14"],"color":["Blue","Red","Green","Purple"],"gender":"Unisex"}).to_string())
        .bind(false).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("IKEA KIVIK 3-Seat Sofa").bind("ikea-kivik-3-seat-sofa")
        .bind("Comfortable 3-seat sofa with deep seats and soft cushions for ultimate relaxation")
        .bind(699.00f64).bind(849.00f64).bind(20i64).bind(furniture_id)
        .bind(r#"["https://images.unsplash.com/photo-1555041469-a586c61ea9bc?w=800","https://images.unsplash.com/photo-1516224498413-84ecf3a1e7fd?w=800"]"#)
        .bind(serde_json::json!({"brand":"IKEA","model":"KIVIK","material":"Polyester fabric","color":["Beige","Dark Gray","Light Blue"],"dimensions":{"width":"228 cm","depth":"95 cm","height":"83 cm"},"seats":3}).to_string())
        .bind(true).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("Breville Barista Express Espresso Machine").bind("breville-barista-express")
        .bind("All-in-one espresso machine with built-in grinder for barista-quality coffee at home")
        .bind(699.95f64).bind(799.95f64).bind(35i64).bind(kitchen_id)
        .bind(r#"["https://images.unsplash.com/photo-1516224498413-84ecf3a1e7fd?w=800","https://images.unsplash.com/photo-1593618998160-e34014e67546?w=800"]"#)
        .bind(serde_json::json!({"brand":"Breville","model":"Barista Express","material":"Stainless Steel","color":["Stainless Steel","Black","Red"],"capacity":"2L water tank","grinder":"Built-in conical burr grinder"}).to_string())
        .bind(true).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("Wüsthof Classic 7-Piece Knife Set").bind("wusthof-classic-7-piece-knife-set")
        .bind("Professional German knife set with precision-forged high-carbon stainless steel blades")
        .bind(449.99f64).bind(549.99f64).bind(40i64).bind(kitchen_id)
        .bind(r#"["https://images.unsplash.com/photo-1593618998160-e34014e67546?w=800","https://images.unsplash.com/photo-1416879595882-3373a0480b5b?w=800"]"#)
        .bind(serde_json::json!({"brand":"Wüsthof","material":"High Carbon Stainless Steel","handle":"Polyoxymethylene (POM)","color":["Black handle"],"pieces":7}).to_string())
        .bind(false).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("Fiskars 3-Piece Garden Tool Set").bind("fiskars-3-piece-garden-tool-set")
        .bind("Durable carbon steel garden tools with comfortable fiberglass handles for all gardening tasks")
        .bind(79.99f64).bind(99.99f64).bind(75i64).bind(garden_id)
        .bind(r#"["https://images.unsplash.com/photo-1416879595882-3373a0480b5b?w=800","https://images.unsplash.com/photo-1555041469-a586c61ea9bc?w=800"]"#)
        .bind(serde_json::json!({"brand":"Fiskars","material":{"handle":"Fiberglass","head":"Carbon Steel"},"color":["Orange","Black"],"pieces":3}).to_string())
        .bind(false).bind(true).execute(pool).await?;

    sqlx::query(insert_product)
        .bind("Bose SoundLink Max Bluetooth Speaker").bind("bose-soundlink-max")
        .bind("Premium portable Bluetooth speaker with powerful sound and 20-hour battery life")
        .bind(399.00f64).bind(449.00f64).bind(45i64).bind(audio_id)
        .bind(r#"["https://images.unsplash.com/photo-1608043152269-423dbba4e7e1?w=800","https://images.unsplash.com/photo-1505740420928-5e560c06d30e?w=800"]"#)
        .bind(serde_json::json!({"brand":"Bose","model":"SoundLink Max","battery_life":"20 hours","waterproof":"IP67","connectivity":"Bluetooth 5.3","color":["Black","White Smoke"]}).to_string())
        .bind(true).bind(true).execute(pool).await?;

    tracing::info!("Database seeded successfully.");
    Ok(())
}
