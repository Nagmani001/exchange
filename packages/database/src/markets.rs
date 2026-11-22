use crate::PgPool;

pub struct NewMarket<'a> {
    pub symbol: &'a str,
    pub base_currency: &'a str,
    pub quote_currency: &'a str,
    pub name: &'a str,
}

pub async fn all_symbols(pool: &PgPool) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(r#"SELECT "symbol" FROM "market""#)
        .fetch_all(pool)
        .await
}

pub async fn active_symbols(pool: &PgPool) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(r#"SELECT "symbol" FROM "market" WHERE "isActive" = true ORDER BY "symbol" ASC"#)
        .fetch_all(pool)
        .await
}

pub async fn delete_except(pool: &PgPool, keep: &[String]) -> sqlx::Result<u64> {
    let res = sqlx::query(r#"DELETE FROM "market" WHERE NOT ("symbol" = ANY($1))"#)
        .bind(keep)
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}

pub async fn insert_spot_markets(pool: &PgPool, markets: &[NewMarket<'_>]) -> sqlx::Result<u64> {
    let now = crate::now();
    let mut inserted = 0;
    for m in markets {
        let res = sqlx::query(
            r#"INSERT INTO "market"
                 ("symbol", "baseCurrency", "quoteCurrency", "name", "category", "tags",
                  "minOrderSize", "tickSize", "isActive", "createdAt", "updatedAt")
               VALUES ($1, $2, $3, $4, 'SPOT', '{}', 0.001, 0.01, true, $5, $5)
               ON CONFLICT ("symbol") DO NOTHING"#,
        )
        .bind(m.symbol)
        .bind(m.base_currency)
        .bind(m.quote_currency)
        .bind(m.name)
        .bind(now)
        .execute(pool)
        .await?;
        inserted += res.rows_affected();
    }
    Ok(inserted)
}
