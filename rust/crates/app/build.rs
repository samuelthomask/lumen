fn main() {
    slint_build::compile("ui/main.slint").expect("rozhraní se nepodařilo přeložit");

    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("../../../shell/res/lumen.ico")
        .set("ProductName", "Lumen")
        .set("FileDescription", "Lumen")
        .compile()
        .expect("ikonu se nepodařilo přidat");
}
