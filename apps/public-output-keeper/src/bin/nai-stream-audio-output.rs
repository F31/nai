fn main() {
    if nai_public_output_keeper::v561_stream_audio_output::run().is_err() {
        eprintln!("NAI_STREAM_AUDIO_FAILED");
        std::process::exit(1);
    }
}
