fn main() {
    tauri_plugin::Builder::new(&["enviar", "escolher"])
        .android_path("android")
        .build();
}
