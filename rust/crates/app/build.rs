fn main() {
    slint_build::compile("ui/main.slint").expect("rozhraní se nepodařilo přeložit");

    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("../../brand/lumen-player.ico")
        .set("ProductName", "Lumen Player")
        .set("FileDescription", "Lumen Player")
        .compile()
        .expect("ikonu se nepodařilo přidat");
}
