//! Announces TableMan on the local network as <name>.local with multicast DNS, the way printers
//! and smart TVs announce themselves. Tablets, phones and computers that support it can then open
//! http://tableman.local:8080 instead of a numeric address.

use std::collections::HashMap;

use mdns_sd::{ServiceDaemon, ServiceInfo};

use crate::config::Config;

pub struct Announcement {
    daemon: ServiceDaemon,
    /// The address to show people, such as http://tableman.local:8080.
    pub url: String,
}

impl Announcement {
    /// Tells the network the name is going away.
    pub fn stop(self) {
        let _ = self.daemon.shutdown();
    }
}

/// Starts answering for <name>.local on every network interface, and lists TableMan as a web
/// service. Returns None when LOCAL_NAME is off, TableMan only listens on this computer, or the
/// network does not allow it; TableMan then works by numeric address as before.
pub fn announce(cfg: &Config) -> Option<Announcement> {
    let name = cfg.local_name.as_deref()?;
    if cfg.host.is_loopback() {
        return None;
    }
    let start = || -> Result<ServiceDaemon, mdns_sd::Error> {
        let daemon = ServiceDaemon::new()?;
        let properties = HashMap::from([("path".to_string(), "/?owner=1".to_string())]);
        // An empty address list with enable_addr_auto() uses the addresses of every interface.
        let info = ServiceInfo::new("_http._tcp.local.", name, &format!("{name}.local."), "", cfg.port, properties)?.enable_addr_auto();
        daemon.register(info)?;
        Ok(daemon)
    };
    match start() {
        Ok(daemon) => {
            let url = if cfg.port == 80 { format!("http://{name}.local") } else { format!("http://{name}.local:{}", cfg.port) };
            Some(Announcement { daemon, url })
        }
        Err(error) => {
            tracing::warn!("Could not announce {name}.local on the network ({error}). Use the numeric address instead.");
            None
        }
    }
}
