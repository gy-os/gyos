#[path = "../network.rs"]
mod network;
use std::{
    fs,
    io::{self, Write},
    path::Path,
    process::Command,
};

fn run(program: &str, args: &[&str]) -> io::Result<()> {
    if Command::new(program).args(args).status()?.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{program} failed.")))
    }
}

fn replace(path: &Path, data: Option<&str>) -> io::Result<()> {
    if let Some(text) = data {
        let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
        let mut file = fs::File::create_new(&tmp)?;
        let result = file
            .write_all(text.as_bytes())
            .and_then(|_| file.sync_all())
            .and_then(|_| fs::rename(&tmp, path));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    } else if path.try_exists()? {
        fs::remove_file(path)
    } else {
        Ok(())
    }
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["enable-wifi"] {
        return run("/usr/bin/systemctl", &["enable", "--now", "iwd.service"]);
    }
    let [name, ip, router, dns] = args.as_slice() else {
        return Err(io::Error::other("Invalid adapter settings."));
    };
    let text = network::render(name, ip, router, dns).map_err(io::Error::other)?;
    if !Path::new("/sys/class/net").join(name).exists() {
        return Err(io::Error::other("Adapter disconnected."));
    }
    let path = network::profile(name);
    let old = match fs::read_to_string(&path) {
        Ok(data) if data.starts_with("# Managed by GYos\n") => Some(data),
        Ok(_) => return Err(io::Error::other("This profile is managed elsewhere.")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let apply = || {
        run("/usr/bin/networkctl", &["reload"])?;
        run("/usr/bin/networkctl", &["reconfigure", name])
    };
    let custom = !ip.is_empty() || !dns.trim().is_empty();
    replace(&path, custom.then_some(text.as_str()))?;
    if let Err(e) = apply() {
        replace(&path, old.as_deref())?;
        let _ = apply();
        return Err(e);
    }
    Ok(())
}
