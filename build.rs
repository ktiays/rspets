use std::env;
use std::path::Path;

mod http_server {
    #[allow(dead_code)]
    pub mod models {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/http_server/models.rs"
        ));
    }

    #[allow(dead_code)]
    pub mod openapi {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/http_server/openapi.rs"
        ));
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=openapi.json");
    println!("cargo:rerun-if-changed=src/http_server/openapi.rs");
    println!("cargo:rerun-if-changed=src/http_server/models.rs");

    let manifest = env::var("CARGO_MANIFEST_DIR").unwrap();
    let out_dir = env::var("OUT_DIR").unwrap();
    http_server::openapi::write_openapi_json(Path::new(&manifest), Path::new(&out_dir));
}
