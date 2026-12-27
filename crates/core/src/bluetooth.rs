//! Bluetooth device facts and which actions make sense, no Windows code.

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub connected: bool,
    pub paired: bool,
    /// Bluetooth LE (true) or classic (false); connect differs.
    pub le: bool,
    pub battery: Option<u8>,
}

impl Device {
    pub fn can_pair(&self) -> bool {
        !self.paired
    }
    pub fn can_connect(&self) -> bool {
        self.paired && !self.connected
    }
    pub fn can_remove(&self) -> bool {
        self.paired
    }
    pub fn status_key(&self) -> &'static str {
        if self.connected {
            "Connected"
        } else if self.paired {
            "Paired"
        } else {
            "Available"
        }
    }
}

/// One row per device: paired and connected facts combine, battery keeps
/// the first reading, unnamed devices are dropped, paired sort first.
pub fn merge(list: Vec<Device>) -> Vec<Device> {
    let mut out: Vec<Device> = vec![];
    for d in list {
        if d.name.trim().is_empty() || d.id.is_empty() {
            continue;
        }
        match out.iter_mut().find(|o| o.id == d.id || (o.name == d.name && o.paired == d.paired)) {
            Some(o) => {
                o.connected |= d.connected;
                o.paired |= d.paired;
                if o.battery.is_none() {
                    o.battery = d.battery;
                }
            }
            None => out.push(d),
        }
    }
    out.sort_by_key(|d| (!d.connected, !d.paired, d.name.to_lowercase()));
    out
}

/// Expanded detail height: status, battery when known, note, buttons.
pub fn detail_height(has_battery: bool, connected: bool) -> f32 {
    34.0 + if has_battery { 24.0 } else { 0.0 } + if connected { 26.0 } else { 0.0 } + 48.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, name: &str, paired: bool, connected: bool) -> Device {
        Device { id: id.into(), name: name.into(), paired, connected, ..Default::default() }
    }

    #[test]
    fn actions_follow_state() {
        let near = dev("1", "Buds", false, false);
        assert!(near.can_pair() && !near.can_connect() && !near.can_remove());
        let paired = dev("1", "Buds", true, false);
        assert!(paired.can_connect() && paired.can_remove() && !paired.can_pair());
        let on = dev("1", "Buds", true, true);
        assert!(!on.can_connect() && on.status_key() == "Connected");
    }

    #[test]
    fn merge_combines_and_sorts() {
        let mut a = dev("1", "Buds", true, false);
        a.battery = Some(80);
        let out = merge(vec![dev("2", "Mouse", false, false), a, dev("1", "Buds", true, true), dev("3", "", false, false)]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].name, "Buds");
        assert!(out[0].connected && out[0].battery == Some(80));
        assert!(detail_height(true, true) > detail_height(false, false));
    }
}
