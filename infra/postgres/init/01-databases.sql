-- Extra databases used by automated tests.
--   edutracer_test       Laravel Pest (RefreshDatabase wipes it on every run)
--   edutracer_rust_test  Rust integration tests (migrated by `just migrate-rust-test`)
CREATE DATABASE edutracer_test;
CREATE DATABASE edutracer_rust_test;
