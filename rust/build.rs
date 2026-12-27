//! Embute no binário o que hoje mora em arquivos do servidor Node: as
//! migrations e a versão. As duas têm uma fonte só enquanto os dois servidores
//! convivem.

use std::{env, fmt::Write, fs, path::Path};

const JOURNAL: &str = "../src/db/migrations/meta/_journal.json";

fn read_json(path: &str) -> serde_json::Value {
    println!("cargo:rerun-if-changed={path}");
    let text = fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn main() {
    let version = read_json("../package.json")["version"]
        .as_str()
        .expect("package.json has a version")
        .to_owned();
    println!("cargo:rustc-env=WATCHPILE_VERSION={version}");

    let root = env::var("CARGO_MANIFEST_DIR").expect("set by cargo");
    let mut source = String::from("&[\n");
    for entry in read_json(JOURNAL)["entries"].as_array().expect("entries") {
        let tag = entry["tag"].as_str().expect("tag");
        let when = entry["when"].as_i64().expect("when");
        let path = Path::new(&root)
            .join("../src/db/migrations")
            .join(format!("{tag}.sql"));
        writeln!(
            source,
            "Migration {{ created_at: {when}, sql: include_str!({path:?}) }},"
        )
        .expect("write to a string");
    }
    source.push(']');

    let out = env::var("OUT_DIR").expect("set by cargo");
    fs::write(Path::new(&out).join("migrations.rs"), source).expect("write migrations.rs");
}
