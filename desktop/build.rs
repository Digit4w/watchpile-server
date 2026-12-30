//! O ícone e o nome que o Windows mostra do programa. Nos outros sistemas eles
//! ficam no pacote, e quem os põe é o `package.mjs`.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../build/icon.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("../build/icon.ico")
        .set("ProductName", "Watchpile")
        .set("FileDescription", "Watchpile")
        .compile()
        .expect("the icon goes into the executable");
}
