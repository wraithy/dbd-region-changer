pub mod regions;
pub mod dns;
pub mod hosts;
pub mod ping;
pub mod aws_ranges;
pub mod commands;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            commands::list_regions,
            commands::current_region,
            commands::apply_region,
            commands::revert,
            commands::is_elevated,
            commands::ping_region,
            commands::open_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
