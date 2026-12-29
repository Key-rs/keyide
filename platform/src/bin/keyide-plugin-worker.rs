fn main() {
    if let Err(error) = keyide_platform::extension_host::wasm_worker::run_worker_process() {
        eprintln!("keyide-plugin-worker: {error}");
        std::process::exit(1);
    }
}
