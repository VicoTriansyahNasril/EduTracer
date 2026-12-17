//! Prints the OpenAPI document. `just gen-api` writes it to contracts/openapi.json.

fn main() {
    println!("{}", api::openapi::openapi_json());
}
