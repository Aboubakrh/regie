//! Annonce et recherche des autres PC sur le réseau local (mDNS).
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    thread,
};

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};

use crate::domain::peer::Device;

const SERVICE: &str = "_regie-sync._tcp.local.";

#[derive(Clone)]
pub struct Nearby {
    pub device: Device,
    pub addresses: Vec<String>,
}

type Registry = Arc<Mutex<HashMap<String, Nearby>>>;

pub struct Discovery {
    daemon: ServiceDaemon,
    found: Registry,
    port: u16,
}

impl Discovery {
    /// `on_change` est appelée quand un PC apparaît ou disparaît.
    pub fn start(own: &Device, port: u16, on_change: impl Fn() + Send + 'static) -> mdns_sd::Result<Self> {
        let daemon = ServiceDaemon::new()?;
        let events = daemon.browse(SERVICE)?;
        let found = Registry::default();
        let this = Self { daemon, found: found.clone(), port };
        this.announce(own)?;

        let own_id = own.id.clone();
        thread::spawn(move || {
            while let Ok(event) = events.recv() {
                let mut registry = found.lock().unwrap_or_else(|e| e.into_inner());
                match event {
                    ServiceEvent::ServiceResolved(info) => {
                        let Some(id) = info.get_property_val_str("id").map(str::to_owned) else { continue };
                        if id == own_id {
                            continue;
                        }
                        let name = info.get_property_val_str("name").unwrap_or("PC").to_owned();
                        let addresses =
                            info.get_addresses_v4().iter().map(|ip| format!("{ip}:{}", info.get_port())).collect();
                        registry.insert(info.get_fullname().to_owned(), Nearby { device: Device { id, name }, addresses });
                    }
                    ServiceEvent::ServiceRemoved(_, fullname) => {
                        registry.remove(&fullname);
                    }
                    _ => continue,
                }
                drop(registry);
                on_change();
            }
        });
        Ok(this)
    }

    /// À rappeler après un changement de nom.
    pub fn announce(&self, own: &Device) -> mdns_sd::Result<()> {
        let host = format!("{}.local.", own.id);
        let properties = [("id", own.id.as_str()), ("name", own.name.as_str())];
        let info = ServiceInfo::new(SERVICE, &own.id, &host, "", self.port, &properties[..])?.enable_addr_auto();
        self.daemon.register(info)
    }

    pub fn nearby(&self) -> Vec<Nearby> {
        self.found.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect()
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}
