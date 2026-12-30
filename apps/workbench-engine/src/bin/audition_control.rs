fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(4..=5).contains(&args.len())
        || args[0] != "--config"
        || args[2] != "--audio-output"
        || args.get(4).is_some_and(|mode| mode != "--sealed-sentence")
    {
        std::process::exit(2);
    }
    let config = args[1].clone().into();
    let audio = args[3].clone().into();
    let result = if args.len() == 5 {
        nai_workbench_engine::live::audition_control::run_with_mode(config, audio, true)
    } else {
        nai_workbench_engine::live::audition_control::run(config, audio)
    };
    if result.is_err() {
        eprintln!("NAI_AUDITION_CONTROL_FAILED");
        std::process::exit(1);
    }
}
