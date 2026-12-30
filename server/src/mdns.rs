//! Announces TableMan on the local network as <name>.local with multicast DNS, the way printers
//! and smart TVs announce themselves. Tablets, phones and computers that support it can then open
//! http://tableman.local:8080 instead of a numeric address. A computer starting TableMan also
//! looks for one already running, to use it rather than start a second restaurant.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};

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

/// Another TableMan running on the local network.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Its name on the network, such as "tableman".
    pub name: String,
    /// Its address, such as http://192.168.1.20:8080.
    pub url: String,
}

/// Looks on the local network for TableMans announcing themselves (see `announce`), for up to
/// `wait`. Only TableMan announces a web service whose path is /?owner=1. Empty when none answers
/// or the network does not allow it.
#[allow(dead_code)]
pub fn find(wait: Duration) -> Vec<Found> {
    const KIND: &str = "_http._tcp.local.";
    let Ok(daemon) = ServiceDaemon::new() else { return Vec::new() };
    let mut found: Vec<Found> = Vec::new();
    if let Ok(events) = daemon.browse(KIND) {
        let end = Instant::now() + wait;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            let Ok(event) = events.recv_timeout(left) else { break };
            let ServiceEvent::ServiceResolved(info) = event else { continue };
            if info.get_property_val_str("path") != Some("/?owner=1") {
                continue;
            }
            // The address other devices use: not a loopback or self-assigned one.
            let Some(ip) = info.get_addresses_v4().into_iter().filter(|ip| !ip.is_loopback() && !ip.is_link_local()).min().copied() else { continue };
            let name = info.get_fullname().split('.').next().unwrap_or("tableman").to_string();
            let url = if info.get_port() == 80 { format!("http://{ip}") } else { format!("http://{ip}:{}", info.get_port()) };
            if !found.iter().any(|f| f.url == url) {
                found.push(Found { name, url });
            }
        }
        let _ = daemon.stop_browse(KIND);
    }
    let _ = daemon.shutdown();
    found
}
