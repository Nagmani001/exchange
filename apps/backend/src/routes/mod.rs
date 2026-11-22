pub mod balance;
pub mod health;
pub mod market_data;
pub mod order;

use actix_web::web;

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.route("/health", web::get().to(health::health))
        .route("/error", web::get().to(health::error))
        .service(
            web::scope("/api/v1")
                .service(
                    web::resource("/order")
                        .route(web::post().to(order::create))
                        .route(web::delete().to(order::cancel)),
                )
                .route("/order/open", web::get().to(order::open_orders))
                .route("/balances", web::get().to(balance::get_balances))
                .route("/balances/assets", web::get().to(balance::assets))
                .route("/balances/claim", web::post().to(balance::claim))
                .route("/depth", web::get().to(market_data::depth))
                .route("/trades", web::get().to(market_data::trades))
                .route("/klines", web::get().to(market_data::klines))
                .route("/tickers", web::get().to(market_data::tickers))
                .route("/openInterest", web::get().to(market_data::open_interest))
                .route("/todos", web::get().to(health::todos)),
        )
        .route(
            "/wapi/v1/marketDataKlines",
            web::get().to(market_data::market_data_klines),
        );
}
