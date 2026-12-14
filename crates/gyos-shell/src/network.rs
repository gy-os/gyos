use std::{
    net::{IpAddr, Ipv4Addr},
    path::PathBuf,
};

pub fn supported(name: &str) -> bool {
    ["en", "eth", "wl"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
        && name.len() <= 15
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn profile(name: &str) -> PathBuf {
    PathBuf::from(format!("/etc/systemd/network/15-gyos-{name}.network"))
}

pub fn render(name: &str, address: &str, gateway: &str, dns: &str) -> Result<String, &'static str> {
    if !supported(name) {
        return Err("Select an Ethernet or Wi-Fi adapter.");
    }
    let mut config = format!("# Managed by GYos\n[Match]\nName={name}\n\n[Network]\n");
    if address.is_empty() && gateway.is_empty() {
        config.push_str("DHCP=yes\n");
    } else {
        let (ip, bits) = address
            .split_once('/')
            .ok_or("Include a prefix, for example 192.168.1.20/24.")?;
        let ip = ip
            .parse::<Ipv4Addr>()
            .map_err(|_| "Invalid IPv4 address.")?;
        let bits = bits
            .parse::<u8>()
            .ok()
            .filter(|n| (1..=32).contains(n))
            .ok_or("Use a prefix from 1 to 32.")?;
        let router = gateway
            .parse::<Ipv4Addr>()
            .map_err(|_| "Enter a valid IPv4 gateway.")?;
        if ip.is_unspecified()
            || ip.is_multicast()
            || ip.is_loopback()
            || router.is_unspecified()
            || router.is_multicast()
            || router.is_loopback()
            || router == ip
        {
            return Err("Check the address and gateway.");
        }
        config.push_str(&format!("DHCP=no\nAddress={ip}/{bits}\nGateway={router}\n"));
    }
    if !dns.trim().is_empty() {
        let servers = dns
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .map(str::parse::<IpAddr>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "Enter DNS server IP addresses separated by commas.")?;
        if !(1..=4).contains(&servers.len())
            || servers
                .iter()
                .any(|s| s.is_unspecified() || s.is_multicast())
        {
            return Err("Enter one to four valid DNS servers.");
        }
        for server in servers {
            config.push_str(&format!("DNS={server}\n"));
        }
        config.push_str(
            "\n[DHCPv4]\nUseDNS=no\n\n[DHCPv6]\nUseDNS=no\n\n[IPv6AcceptRA]\nUseDNS=no\n",
        );
    } else if !address.is_empty() {
        return Err("Enter DNS servers for a manual IPv4 address.");
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auto_and_manual() {
        let auto = render("ens33", "", "", "").unwrap();
        assert!(auto.contains("DHCP=yes") && !auto.contains("DNS="));
        let dns = render("wlp2s0", "", "", "1.1.1.1, 2606:4700:4700::1111").unwrap();
        assert_eq!(dns.matches("UseDNS=no").count(), 3);
        assert!(dns.contains("DNS=2606:4700:4700::1111"));
        assert!(
            render("eth0", "10.0.0.21/24", "10.0.0.1", "10.0.0.1")
                .unwrap()
                .contains("DHCP=no")
        );
    }
    #[test]
    fn reject_invalid_input() {
        for name in ["lo", "en*", "en../foo", "eth0\nDNS=1", "--help"] {
            assert!(render(name, "", "", "").is_err());
        }
        for dns in ["1.2.3.400", ",", "0.0.0.0", "1.1.1.1\n[Route]"] {
            assert!(render("ens33", "", "", dns).is_err());
        }
        assert!(render("ens33", "10.0.0.1/34", "10.0.0.2", "1.1.1.1").is_err());
    }
}
