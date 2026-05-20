use actix_web::{get, post, web, HttpResponse};
use adblock::Engine;
use adblock::lists::ParseOptions;
use adblock::regex_manager::RegexManagerDiscardPolicy;
use adblock::request::Request;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct FilterState {
    pub engine_default: Arc<Mutex<Engine>>,
    pub engine_custom: Arc<Mutex<Engine>>,
}

#[derive(Deserialize)]
struct FilterRequest {
    url: String,
    request_type: String,
    referer: String,
    #[serde(default)]
    custom: bool,
}

#[derive(Serialize)]
struct StatusResponse {
    status: &'static str,
}

#[derive(Serialize)]
struct FilterResult {
    blocked: bool,
}

pub fn engine_from_rules<'a>(rules: impl Iterator<Item = &'a str>) -> Engine {
    let policy = RegexManagerDiscardPolicy {
        cleanup_interval: Duration::from_secs(60),
        discard_unused_time: Duration::from_secs(300),
    };
    let mut engine = Engine::from_rules(rules, ParseOptions::default());
    engine.set_regex_discard_policy(policy);
    engine
}

pub fn build_filter_engine(filename: &str) -> Arc<Mutex<Engine>> {
    let file_content = std::fs::read_to_string(filename)
        .unwrap_or_else(|_| panic!("Failed to read filter list file: {}", filename));

    let rules: Vec<&str> = file_content
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();

    Arc::new(Mutex::new(engine_from_rules(rules.into_iter())))
}

#[get("/status")]
pub async fn status() -> HttpResponse {
    HttpResponse::Ok().json(StatusResponse { status: "UP" })
}

#[post("/filter")]
pub async fn filter(
    data: web::Data<FilterState>,
    req: web::Json<FilterRequest>,
) -> HttpResponse {
    let engine = if req.custom {
        &data.engine_custom
    } else {
        &data.engine_default
    };

    let engine = match engine.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            log::error!("Mutex poisoned: {:?}", poisoned);
            poisoned.into_inner()
        }
    };

    let request = match Request::new(&req.url, &req.referer, &req.request_type) {
        Ok(r) => r,
        Err(e) => {
            log::error!(
                "Bad request: url={}, referer={}, type={}, error={:?}",
                req.url,
                req.referer,
                req.request_type,
                e
            );
            return HttpResponse::BadRequest().body("Invalid URL");
        }
    };

    let result = engine.check_network_request(&request);
    HttpResponse::Ok().json(FilterResult { blocked: result.matched })
}
