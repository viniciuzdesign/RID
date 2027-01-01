//! Ponte mínima com o Android: enviar o backup ao Google Drive e escolher um arquivo.
//! A interface chama direto os comandos do Kotlin (`plugin:arquivos|enviar` e `|escolher`).
//! O conteúdo do backup é montado e validado em Rust (`src-tauri/src/backup.rs`).

use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("arquivos")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            _api.register_android_plugin("com.viniciuzdesign.rid.arquivos", "ArquivosPlugin")?;
            Ok(())
        })
        .build()
}
