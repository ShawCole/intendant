//! Server library for the intendant workspace product: the core
//! plus its transports, the PostgreSQL implementation of the
//! store boundary, workers, and provider integrations.

pub mod caldav_provider;
pub mod fleet_runner;
pub mod http;
pub mod imap_provider;
pub mod pgstore;

pub use http::{serve_listener, App, SignInDelivery};
pub use pgstore::PgStore;
