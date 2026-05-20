use actix_web::{web, App, HttpServer};
use rust_adblocker_api::{build_filter_engine, filter, status, FilterState};

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    env_logger::init_from_env(env_logger::Env::default().default_filter_or("info"));

    let engine_default = build_filter_engine("easylist.txt");
    let engine_custom = build_filter_engine("custom-list.txt");

    log::info!("rust-adblocker-api running on http://0.0.0.0:8080");

    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(FilterState {
                engine_default: engine_default.clone(),
                engine_custom: engine_custom.clone(),
            }))
            .service(filter)
            .service(status)
    })
    .bind("0.0.0.0:8080")?
    .run()
    .await
}

