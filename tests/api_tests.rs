use actix_web::{test, web, App};
use actix_web::http::StatusCode;
use rust_adblocker_api::{engine_from_rules, filter, status, FilterState};
use serde_json::json;
use std::sync::{Arc, Mutex};

fn make_test_state() -> FilterState {
    let default_engine = engine_from_rules(["||ads.example.com^"].iter().copied());
    let custom_engine = engine_from_rules(["||custom-blocked.example.com^"].iter().copied());
    FilterState {
        engine_default: Arc::new(Mutex::new(default_engine)),
        engine_custom: Arc::new(Mutex::new(custom_engine)),
    }
}

macro_rules! init_app {
    ($state:expr) => {
        test::init_service(
            App::new()
                .app_data(web::Data::new($state))
                .service(filter)
                .service(status),
        )
        .await
    };
}

#[actix_web::test]
async fn test_status_returns_up() {
    let app = init_app!(make_test_state());
    let req = test::TestRequest::get().uri("/status").to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = test::read_body_json(resp).await;
    assert_eq!(body["status"], "UP");
}

#[actix_web::test]
async fn test_filter_not_blocked() {
    let app = init_app!(make_test_state());
    let req = test::TestRequest::post()
        .uri("/filter")
        .set_json(json!({
            "url": "https://example.com/page",
            "request_type": "document",
            "referer": "https://example.com"
        }))
        .to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = test::read_body_json(resp).await;
    assert_eq!(body["blocked"], false);
}

#[actix_web::test]
async fn test_filter_blocked_by_default_engine() {
    let app = init_app!(make_test_state());
    let req = test::TestRequest::post()
        .uri("/filter")
        .set_json(json!({
            "url": "https://ads.example.com/banner.png",
            "request_type": "image",
            "referer": "https://example.com"
        }))
        .to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = test::read_body_json(resp).await;
    assert_eq!(body["blocked"], true);
}

#[actix_web::test]
async fn test_filter_custom_engine_blocks() {
    let app = init_app!(make_test_state());
    let req = test::TestRequest::post()
        .uri("/filter")
        .set_json(json!({
            "url": "https://custom-blocked.example.com/ad.js",
            "request_type": "script",
            "referer": "https://example.com",
            "custom": true
        }))
        .to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = test::read_body_json(resp).await;
    assert_eq!(body["blocked"], true);
}

#[actix_web::test]
async fn test_filter_custom_engine_does_not_block_default_rules() {
    let app = init_app!(make_test_state());
    let req = test::TestRequest::post()
        .uri("/filter")
        .set_json(json!({
            "url": "https://ads.example.com/banner.png",
            "request_type": "image",
            "referer": "https://example.com",
            "custom": true
        }))
        .to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = test::read_body_json(resp).await;
    assert_eq!(body["blocked"], false);
}

#[actix_web::test]
async fn test_filter_invalid_url_returns_400() {
    let app = init_app!(make_test_state());
    let req = test::TestRequest::post()
        .uri("/filter")
        .set_json(json!({
            "url": "not-a-valid-url",
            "request_type": "image",
            "referer": "https://example.com"
        }))
        .to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[actix_web::test]
async fn test_stress_parallel_requests() {
    use futures::future::join_all;
    use std::time::Instant;

    let app = init_app!(make_test_state());

    const N: usize = 1000;

    let app = &app;
    let start = Instant::now();

    let futs: Vec<_> = (0..N)
        .map(|i| {
            let (url, request_type, custom, expected_status, expected_blocked) = match i % 4 {
                0 => ("https://ads.example.com/banner.png", "image", false, 200u16, Some(true)),
                1 => ("https://example.com/page", "document", false, 200, Some(false)),
                2 => ("https://custom-blocked.example.com/ad.js", "script", true, 200, Some(true)),
                _ => ("not-a-url", "image", false, 400, None),
            };

            let req = test::TestRequest::post()
                .uri("/filter")
                .set_json(json!({
                    "url": url,
                    "request_type": request_type,
                    "referer": "https://example.com",
                    "custom": custom,
                }))
                .to_request();

            async move {
                let resp = test::call_service(app, req).await;
                assert_eq!(resp.status().as_u16(), expected_status, "unexpected status for request {}", i);
                if let Some(blocked) = expected_blocked {
                    let body: serde_json::Value = test::read_body_json(resp).await;
                    assert_eq!(body["blocked"], blocked, "unexpected blocked value for request {}", i);
                }
            }
        })
        .collect();

    join_all(futs).await;

    let elapsed = start.elapsed();
    println!(
        "\n[stress] {} requests completed in {:.2?} ({:.0} req/s)",
        N,
        elapsed,
        N as f64 / elapsed.as_secs_f64()
    );
}
