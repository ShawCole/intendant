//! Server binary entry point.
//!
//! Configuration is environment-only: DATABASE_URL (required),
//! BIND (default 127.0.0.1:8080), UI_DIST (default apps/ui/dist),
//! SIGNIN_DELIVERY (dev | log | webhook; default dev) with
//! SIGNIN_WEBHOOK_URL for the webhook mode.
//! The connection string is never printed.

use intendant_core_domain::Domain;
use intendant_server::{serve_listener, App, PgStore};
use std::net::TcpListener;
use std::sync::Arc;

fn main() {
    let connection = match std::env::var("DATABASE_URL") {
        Ok(value) if !value.is_empty() => value,
        _ => {
            eprintln!("intendant-server: DATABASE_URL is not set");
            std::process::exit(2);
        }
    };
    let store = match PgStore::connect(&connection) {
        Ok(store) => store,
        Err(e) => {
            eprintln!("intendant-server: store connection failed: {e}");
            std::process::exit(2);
        }
    };
    let signin_delivery = match std::env::var("SIGNIN_DELIVERY").as_deref() {
        Ok("log") => intendant_server::SignInDelivery::Log,
        Ok("webhook") => {
            let url = std::env::var("SIGNIN_WEBHOOK_URL").unwrap_or_default();
            if url.is_empty() {
                eprintln!("intendant-server: SIGNIN_DELIVERY=webhook needs SIGNIN_WEBHOOK_URL");
                std::process::exit(2);
            }
            intendant_server::SignInDelivery::Webhook(url)
        }
        _ => intendant_server::SignInDelivery::Dev,
    };
    let bind = std::env::var("BIND").unwrap_or_else(|_| "127.0.0.1:8080".to_string());
    let dist = std::env::var("UI_DIST").unwrap_or_else(|_| "apps/ui/dist".to_string());
    // The runner (Phase E, item 35): INTENDANT_RUNNER=fleet
    // routes plan derivation to a fleet seat; anything else
    // keeps the built-in simulated runner. A fleet setting
    // without its endpoint is a startup error, never a
    // silent fall-back to simulation.
    let runner: std::sync::Arc<dyn intendant_core_domain::agents::RunnerPort + Send + Sync> =
        match std::env::var("INTENDANT_RUNNER").as_deref() {
            Ok("fleet") => match intendant_server::fleet_runner::FleetSeatRunner::from_env() {
                Ok(runner) => std::sync::Arc::new(runner),
                Err(e) => {
                    eprintln!("intendant-server: INTENDANT_RUNNER=fleet but {e}");
                    std::process::exit(1);
                }
            },
            _ => std::sync::Arc::new(intendant_core_domain::agents::SimulatedRunner),
        };
    let app = Arc::new(App {
        domain: Domain::with_defaults(store),
        dist: dist.into(),
        provider: std::sync::Arc::new(intendant_server::imap_provider::DispatchProvider::new()),
        runner: runner.clone(),
        signin_delivery,
    });
    let listener = match TcpListener::bind(&bind) {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("intendant-server: cannot bind {bind}: {e}");
            std::process::exit(2);
        }
    };
    // Phase D (ledger 259): the routine driver. Every five
    // seconds it ticks schedule routines and consumes events
    // for event routines in every workspace, so routines fire
    // on their own \u{2014} the CRM keeps itself up to date
    // without anyone pressing Run now. A failure is logged;
    // the loop and the server carry on.
    match PgStore::connect(&connection) {
        Ok(driver_store) => {
            let driver_domain = Domain::with_defaults(driver_store);
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(5));
                match driver_domain.drive_routines(&*runner) {
                    Ok(runs) => {
                        if !runs.is_empty() {
                            eprintln!(
                                "intendant-server: routine driver completed {} run(s)",
                                runs.len()
                            );
                        }
                    }
                    Err(e) => {
                        eprintln!("intendant-server: routine driver error: {e}");
                    }
                }
            });
        }
        Err(e) => {
            eprintln!("intendant-server: routine driver store connection failed: {e}");
        }
    }
    println!("intendant-server: listening on {bind}");
    if let Err(e) = serve_listener(app, listener) {
        eprintln!("intendant-server: serve failed: {e}");
        std::process::exit(1);
    }
}
