use serde::Serialize;

pub fn print_json<T: Serialize>(value: &T) -> Result<(), String> {
    let rendered = serde_json::to_string_pretty(value)
        .map_err(|err| format!("json serialization failed: {err}"))?;
    println!("{rendered}");
    Ok(())
}

pub fn print_error(json: bool, message: &str) {
    if json {
        let payload = serde_json::json!({ "error": message });
        if let Ok(rendered) = serde_json::to_string_pretty(&payload) {
            eprintln!("{rendered}");
            return;
        }
    }
    eprintln!("error: {message}");
}
