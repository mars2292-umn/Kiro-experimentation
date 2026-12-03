//! The `verus-cov` binary. A stub until the pipeline is wired (task 23.6).

fn main() {
    eprintln!("verus-cov: not implemented yet");
    std::process::exit(verus_cov_cli::exit::ExitStatus::InternalError.code());
}
