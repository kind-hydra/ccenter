use owo_colors::{OwoColorize, Stream::Stdout};
pub fn log(tag: &str, msg: &str) {
    let t = match tag {
        "rpc"    => tag.if_supports_color(Stdout, |x| x.cyan()).to_string(),
        "tunnel" => tag.if_supports_color(Stdout, |x| x.magenta()).to_string(),
        "github" => tag.if_supports_color(Stdout, |x| x.green()).to_string(),
        "sys"    => tag.if_supports_color(Stdout, |x| x.bright_blue()).to_string(),
        "ok"     => tag.if_supports_color(Stdout, |x| x.bright_green()).to_string(),
        "fail"   => tag.if_supports_color(Stdout, |x| x.red()).to_string(),
        _        => tag.to_string(),
    };
    println!("[{t}] {msg}");
}
