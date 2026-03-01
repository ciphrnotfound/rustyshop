use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use serde::Serialize;
use sqlx::{sqlite::SqlitePoolOptions, FromRow, SqlitePool};
use std::env;


#[derive(Debug, Serialize, FromRow)]
struct Product {
    id: i64, 
    name: String,
    price: i64,
    stock: i64,
}


type AppState = SqlitePool;

#[tokio::main]
async fn main() {
    
    dotenvy::dotenv().ok();
    let db_url = env::var("DATABASE_URL").expect("DATABASE_URL missing in .env");

      
    println!("Connecting to SQLite database...");
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect(&db_url)
        .await
        .expect("Failed to connect to sqlite");

    // 4. Creating the table (Raw SQL compilation!)
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS products (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            price INTEGER NOT NULL,
            stock INTEGER NOT NULL
        );"
    )
    .execute(&pool)
    .await
    .unwrap();

    // 5. Seeding data (only if the table is empty)
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM products")
        .fetch_one(&pool)
        .await
        .unwrap();

    if count.0 == 0 {
        sqlx::query(
            "INSERT INTO products (name, price, stock) VALUES 
            ('MacBook Pro', 2000, 5),
            ('AirPods Pro', 200, 100);"
        )
        .execute(&pool)
        .await
        .unwrap();
        println!("Database seeded with initial products!");
    }

    // 6. Provide the database pool as the new State for Axum handlers
    let app = Router::new()
        .route("/", get(health_check))
        .route("/inventory", get(view_inventory))
        .route("/buy/{id}", post(buy_product))
        .with_state(pool);

    println!("RustyShop is live at http://localhost:3000");
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn health_check() -> &'static str {
    "RustyShop DB Engine is online."
}

// 7. Viewing inventory via SQL
async fn view_inventory(State(pool): State<AppState>) -> Json<Vec<Product>> {
    // We send a raw SQL SELECT query to the database, and tell SQLx to 
    // magically turn the results into a Vec<Product>
    let products = sqlx::query_as::<_, Product>("SELECT * FROM products")
        .fetch_all(&pool)
        .await
        .unwrap();

    Json(products)
}

// 8. Buying a product with Database Transactions!
async fn buy_product(
    State(pool): State<AppState>,
    Path(id): Path<i64>,
) -> (StatusCode, String) {
    let mut tx = pool.begin().await.unwrap();

    let product: Option<Product> = sqlx::query_as::<_, Product>(
        "SELECT * FROM products WHERE id = ?"
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .unwrap();

    if let Some(p) = product {
        if p.stock == 0 {
            return (StatusCode::CONFLICT, format!("Sorry! {} is completely sold out!", p.name));
        }

        sqlx::query("UPDATE products SET stock = stock - 1 WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await
            .unwrap();

        tx.commit().await.unwrap();

        return (StatusCode::OK, format!("Purchased {}! {} units remaining in database.", p.name, p.stock - 1));
    }

    (StatusCode::NOT_FOUND, String::from("Product not found!"))
}
