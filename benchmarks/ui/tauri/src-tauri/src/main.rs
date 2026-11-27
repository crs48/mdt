#[tauri::command]
fn bench_log(message: String) { println!("{message}"); }
fn main() { tauri::Builder::default().invoke_handler(tauri::generate_handler![bench_log]).run(tauri::generate_context!()).expect("benchmark app"); }
