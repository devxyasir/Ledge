//! Connection, Wi-Fi networks, Bluetooth.
use crate::Post;
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;
use windows::core::*;
use windows::Devices::Bluetooth::*;
use windows::Devices::Enumeration::*;
use windows::Devices::Radios::*;
use windows::Networking::Connectivity::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::WiFi::*;

pub use ledge_core::bluetooth::Device as Bluetooth;
pub use ledge_core::wifi::{Network as Wifi, Security};
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Net {
    pub online: bool,
    /// Name of the connection; the network's name on Wi-Fi.
    pub name: String,
    pub wireless: bool,
    /// 0–4.
    pub bars: u8,
    /// `None`: this computer has no such radio.
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub networks: Vec<Wifi>,
    /// Windows wants the location permission before it lists networks.
    pub blocked: bool,
    /// The network that could not be joined last time.
    pub failed: Option<String>,
    /// Message key for the last Wi-Fi failure, shown in the panel.
    pub error: Option<String>,
    pub devices: Vec<Bluetooth>,
    /// Mobile hotspot: None when Windows offers no tethering here.
    pub hotspot: Option<bool>,
    pub bt_error: Option<String>,
}
#[derive(Clone, Debug)]
pub enum Cmd {
    Refresh,
    /// Look around for networks and devices.
    Scan,
    WifiPower(bool),
    BluetoothPower(bool),
    /// SSID, password when typed, join automatically.
    Connect(String, Option<String>, bool),
    /// Forget a saved profile by its Windows profile name.
    Forget(String),
    /// See whether joining this network has worked; so many looks are left.
    Check(String, u8),
    Disconnect,
    BtPair(String),
    BtConnect(String, bool),
    BtRemove(String),
    Hotspot(bool),
}

fn radio(kind: RadioKind) -> Option<Radio> {
    Radio::GetRadiosAsync().ok()?.join().ok()?.into_iter().find(|r| r.Kind().is_ok_and(|k| k == kind))
}
fn power(kind: RadioKind, on: bool) {
    let _ = Radio::RequestAccessAsync().and_then(|a| a.join());
    if let Some(r) = radio(kind) {
        let _ = r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).and_then(|a| a.join());
    }
}

fn status(n: &mut Net) {
    (n.online, n.name, n.wireless, n.bars) = (false, String::new(), false, 0);
    let Ok(p) = NetworkInformation::GetInternetConnectionProfile() else { return };
    n.online = p.GetNetworkConnectivityLevel().is_ok_and(|l| l == NetworkConnectivityLevel::InternetAccess);
    n.wireless = p.IsWlanConnectionProfile().unwrap_or(false);
    n.name = p.ProfileName().map(|s| s.to_string()).unwrap_or_default();
    n.bars = p.GetSignalBars().and_then(|b| b.Value()).unwrap_or(4).min(4);
}

struct Wlan {
    handle: HANDLE,
    interface: GUID,
}
impl Wlan {
    fn open() -> Option<Wlan> {
        unsafe {
            let (mut v, mut h) = (0, HANDLE::default());
            if WlanOpenHandle(2, None, &mut v, &mut h) != 0 {
                return None;
            }
            let mut l = std::ptr::null_mut();
            let mut w = Wlan { handle: h, interface: GUID::zeroed() };
            if WlanEnumInterfaces(h, None, &mut l) != 0 || l.is_null() {
                return None;
            }
            let found = (*l).dwNumberOfItems > 0;
            if found {
                w.interface = (*l).InterfaceInfo[0].InterfaceGuid;
            }
            WlanFreeMemory(l as _);
            found.then_some(w)
        }
    }
    fn list(&self) -> std::result::Result<Vec<Wifi>, u32> {
        unsafe {
            let mut l = std::ptr::null_mut();
            let r = WlanGetAvailableNetworkList(self.handle, &self.interface, 0, None, &mut l);
            if r != 0 || l.is_null() {
                return Err(r);
            }
            let mut out: Vec<Wifi> = vec![];
            for n in std::slice::from_raw_parts((*l).Network.as_ptr(), (*l).dwNumberOfItems as usize) {
                let s = &n.dot11Ssid;
                let ssid = String::from_utf8_lossy(&s.ucSSID[..(s.uSSIDLength as usize).min(32)]).into_owned();
                if ssid.is_empty() {
                    continue;
                }
                let secure = n.bSecurityEnabled.as_bool();
                out.push(Wifi {
                    ssid,
                    signal: n.wlanSignalQuality,
                    secure,
                    known: n.dwFlags & 2 != 0,
                    connected: n.dwFlags & 1 != 0,
                    profile: crate::util::text(&n.strProfileName),
                    security: Security::from_auth_cipher(n.dot11DefaultAuthAlgorithm.0, n.dot11DefaultCipherAlgorithm.0, secure),
                    ..Default::default()
                });
            }
            WlanFreeMemory(l as _);
            let mut out = ledge_core::wifi::merge(out);
            for w in &mut out {
                if let Some(freq) = self.strongest_freq(&w.ssid, w.secure) {
                    (w.band, w.channel) = ledge_core::wifi::band_channel(freq);
                }
                if w.known && !w.profile.is_empty() {
                    w.auto = self.profile_xml(&w.profile).is_some_and(|xml| ledge_core::wifi::profile_auto(&xml));
                }
                if w.connected {
                    w.ip = local_ip();
                }
            }
            Ok(out)
        }
    }
    /// Centre frequency of the strongest access point with this name.
    fn strongest_freq(&self, ssid: &str, secure: bool) -> Option<u32> {
        unsafe {
            let mut dot = DOT11_SSID::default();
            let bytes = ssid.as_bytes();
            dot.uSSIDLength = bytes.len().min(32) as u32;
            dot.ucSSID[..dot.uSSIDLength as usize].copy_from_slice(&bytes[..dot.uSSIDLength as usize]);
            let mut l = std::ptr::null_mut();
            if WlanGetNetworkBssList(self.handle, &self.interface, Some(&dot), dot11_BSS_type_any, secure, None, &mut l) != 0 || l.is_null() {
                return None;
            }
            let best = std::slice::from_raw_parts((*l).wlanBssEntries.as_ptr(), (*l).dwNumberOfItems as usize).iter().max_by_key(|e| e.uLinkQuality).map(|e| e.ulChCenterFrequency);
            WlanFreeMemory(l as _);
            best
        }
    }
    /// A saved profile's XML. It can hold a protected key, so it is only
    /// read for the join mode and written back unchanged apart from that.
    fn profile_xml(&self, profile: &str) -> Option<String> {
        unsafe {
            let mut xml = PWSTR::null();
            if WlanGetProfile(self.handle, &self.interface, &HSTRING::from(profile), None, &mut xml, None, None) != 0 || xml.is_null() {
                return None;
            }
            let text = xml.to_string().ok();
            WlanFreeMemory(xml.as_ptr() as _);
            text
        }
    }
    fn set_profile(&self, xml: &str, replace: bool) -> u32 {
        unsafe {
            let mut why = 0;
            WlanSetProfile(self.handle, &self.interface, 0, &HSTRING::from(xml), None, replace, None, &mut why)
        }
    }
    /// Ok(true): a new password is being tried, so watch whether it joins.
    /// Err: a WLAN error code for a clear message.
    fn connect(&self, ssid: &str, password: Option<&str>, auto: bool) -> std::result::Result<bool, u32> {
        let list = self.list().unwrap_or_default();
        let Some(w) = list.iter().find(|w| w.ssid == ssid) else { return Err(1168) };
        let name = match password {
            Some(p) => {
                let r = self.set_profile(&ledge_core::wifi::profile_xml(ssid, p, auto, w.security), true);
                if r != 0 {
                    return Err(r);
                }
                ssid.to_string()
            }
            None if w.known => {
                // Honour the checkbox on the saved profile too.
                if w.auto != auto {
                    if let Some(xml) = self.profile_xml(&w.profile) {
                        self.set_profile(&ledge_core::wifi::with_auto(&xml, auto), true);
                    }
                }
                w.profile.clone()
            }
            None if !w.secure => {
                let r = self.set_profile(&ledge_core::wifi::profile_xml(ssid, "", auto, w.security), false);
                if r != 0 {
                    return Err(r);
                }
                ssid.to_string()
            }
            None => return Err(87),
        };
        let name = HSTRING::from(name.as_str());
        let c = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(name.as_ptr()), dot11BssType: dot11_BSS_type_any, ..Default::default() };
        let r = unsafe { WlanConnect(self.handle, &self.interface, &c, None) };
        if r != 0 {
            return Err(r);
        }
        Ok(password.is_some())
    }
    fn forget(&self, profile: &str) -> u32 {
        unsafe { WlanDeleteProfile(self.handle, &self.interface, &HSTRING::from(profile), None) }
    }
}
/// The address Windows would use to reach the internet, without sending
/// anything: connecting a UDP socket only picks the local end.
fn local_ip() -> Option<String> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}
impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.handle, None);
        }
    }
}
fn devices() -> Vec<Bluetooth> {
    const CONNECTED: &HSTRING = h!("System.Devices.Aep.IsConnected");
    const BATTERY: &HSTRING = h!("{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2");
    let ask = |selector: Result<HSTRING>, paired: bool, le: bool| -> Result<Vec<Bluetooth>> {
        let props: windows_collections::IIterable<HSTRING> = vec![CONNECTED.clone()].into();
        let all = DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(&selector?, &props)?.join()?;
        Ok(all
            .into_iter()
            .filter_map(|d| {
                let on = d.Properties().ok()?.Lookup(CONNECTED).ok().and_then(|v| v.cast::<windows::Foundation::IReference<bool>>().ok()?.Value().ok()).unwrap_or(false);
                Some(Bluetooth { id: d.Id().ok()?.to_string(), name: d.Name().ok()?.to_string(), connected: on, paired, le, battery: None })
            })
            .collect())
    };
    let mut out = ask(BluetoothDevice::GetDeviceSelectorFromPairingState(true), true, false).unwrap_or_default();
    out.extend(ask(BluetoothLEDevice::GetDeviceSelectorFromPairingState(true), true, true).unwrap_or_default());
    // Nearby unpaired devices, for the add-device flow. Named ones only,
    // capped: a busy street should not flood the panel.
    let mut near = ask(BluetoothLEDevice::GetDeviceSelectorFromPairingState(false), false, true).unwrap_or_default();
    near.extend(ask(BluetoothDevice::GetDeviceSelectorFromPairingState(false), false, false).unwrap_or_default());
    near.retain(|d| !d.name.trim().is_empty());
    near.truncate(12);
    out.extend(near);
    if out.iter().any(|d| d.connected) {
        let levels = || -> Result<Vec<(String, u8)>> {
            let props: windows_collections::IIterable<HSTRING> = vec![BATTERY.clone()].into();
            let all = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(h!("System.Devices.DeviceInstanceId:~<\"BTH\""), &props, DeviceInformationKind::Device)?.join()?;
            Ok(all
                .into_iter()
                .filter_map(|d| {
                    let v = d.Properties().ok()?.Lookup(BATTERY).ok()?.cast::<windows::Foundation::IReference<u8>>().ok()?.Value().ok()?;
                    Some((d.Name().ok()?.to_string(), v))
                })
                .collect())
        };
        for (name, v) in levels().unwrap_or_default() {
            if let Some(d) = out.iter_mut().find(|d| d.connected && name.starts_with(&d.name)) {
                d.battery = Some(v.min(100));
            }
        }
    }
    ledge_core::bluetooth::merge(out)
}

fn bt_pair(id: &str) -> bool {
    let Ok(info) = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id)).and_then(|a| a.join()) else { return false };
    // PairAsync shows the Windows pairing prompt when one is needed.
    info.Pairing().and_then(|p| p.PairAsync()).and_then(|a| a.join()).is_ok_and(|r| r.Status().is_ok_and(|s| s == DevicePairingResultStatus::Paired))
}
fn bt_remove(id: &str) -> bool {
    let Ok(info) = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id)).and_then(|a| a.join()) else { return false };
    info.Pairing().and_then(|p| p.UnpairAsync()).and_then(|a| a.join()).is_ok_and(|r| r.Status().is_ok_and(|s| s == DeviceUnpairingResultStatus::Unpaired))
}
/// Asking for the device's services is what makes Windows connect to it.
/// There is no public API to disconnect a system Bluetooth device, so the
/// panel says so and links to Windows settings instead of pretending.
fn bt_connect(id: &str, le: bool) -> bool {
    if le {
        BluetoothLEDevice::FromIdAsync(&HSTRING::from(id)).and_then(|a| a.join()).and_then(|d| d.GetGattServicesAsync()).and_then(|a| a.join()).is_ok()
    } else {
        BluetoothDevice::FromIdAsync(&HSTRING::from(id)).and_then(|a| a.join()).and_then(|d| d.GetRfcommServicesAsync()).and_then(|a| a.join()).is_ok()
    }
}

fn hotspot_manager() -> Option<windows::Networking::NetworkOperators::NetworkOperatorTetheringManager> {
    let profile = NetworkInformation::GetInternetConnectionProfile().ok()?;
    windows::Networking::NetworkOperators::NetworkOperatorTetheringManager::CreateFromConnectionProfile(&profile).ok()
}
fn hotspot_on() -> Option<bool> {
    use windows::Networking::NetworkOperators::TetheringOperationalState;
    hotspot_manager()?.TetheringOperationalState().ok().map(|s| s == TetheringOperationalState::On)
}

pub fn start(post: Post<Net>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("network", move || {
        let send = own.clone();
        let _ = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
            let _ = send.send(Cmd::Refresh);
            Ok(())
        }));
        for kind in [RadioKind::WiFi, RadioKind::Bluetooth] {
            if let Some(r) = radio(kind) {
                let send = own.clone();
                let _ = r.StateChanged(&windows::Foundation::TypedEventHandler::new(move |_, _| {
                    let _ = send.send(Cmd::Refresh);
                    Ok(())
                }));
                // Keep it: the event dies with the object.
                std::mem::forget(r);
            }
        }
        let mut net = Net::default();
        let mut last = None;
        let mut cmd = Cmd::Refresh;
        loop {
            let scan = matches!(cmd, Cmd::Scan);
            match cmd {
                Cmd::WifiPower(on) => {
                    power(RadioKind::WiFi, on);
                    later(&own, 1200, Cmd::Scan);
                }
                Cmd::BluetoothPower(on) => power(RadioKind::Bluetooth, on),
                Cmd::Connect(ssid, pw, auto) => {
                    net.failed = None;
                    net.error = None;
                    match Wlan::open().map(|w| w.connect(&ssid, pw.as_deref(), auto)) {
                        Some(Ok(true)) => later(&own, 1500, Cmd::Check(ssid, 10)),
                        Some(Ok(false)) => {}
                        Some(Err(code)) => {
                            net.failed = Some(ssid);
                            net.error = Some(ledge_core::wifi::error_key(code).into());
                        }
                        None => {
                            net.failed = Some(ssid);
                            net.error = Some(ledge_core::wifi::error_key(5).into());
                        }
                    }
                    later(&own, 2500, Cmd::Scan);
                }
                Cmd::Forget(profile) => {
                    if let Some(w) = Wlan::open() {
                        let r = w.forget(&profile);
                        if r != 0 {
                            net.error = Some(ledge_core::wifi::error_key(r).into());
                        }
                    }
                    later(&own, 600, Cmd::Scan);
                }
                Cmd::Check(ssid, left) => {
                    if let Some(w) = Wlan::open() {
                        let on = w.list().is_ok_and(|l| l.iter().any(|w| w.ssid == ssid && w.connected));
                        if on {
                            later(&own, 0, Cmd::Scan);
                        } else if left > 0 {
                            later(&own, 1500, Cmd::Check(ssid, left - 1));
                        } else {
                            // A wrong password must not stay, or nobody would be asked for the right one.
                            w.forget(&ssid);
                            net.failed = Some(ssid);
                            net.error = Some(ledge_core::wifi::error_key(0).into());
                            later(&own, 0, Cmd::Scan);
                        }
                    }
                }
                Cmd::Disconnect => unsafe {
                    if let Some(w) = Wlan::open() {
                        WlanDisconnect(w.handle, &w.interface, None);
                    }
                    later(&own, 800, Cmd::Scan);
                },
                Cmd::BtPair(id) => {
                    net.bt_error = if bt_pair(&id) { None } else { Some("Pairing did not finish. Put the device in pairing mode and try again".into()) };
                    later(&own, 800, Cmd::Scan);
                }
                Cmd::BtConnect(id, le) => {
                    net.bt_error = if bt_connect(&id, le) { None } else { Some("Could not connect. Make sure the device is on and nearby".into()) };
                    later(&own, 1200, Cmd::Scan);
                }
                Cmd::BtRemove(id) => {
                    net.bt_error = if bt_remove(&id) { None } else { Some("Windows did not remove the device".into()) };
                    later(&own, 800, Cmd::Scan);
                }
                Cmd::Hotspot(on) => {
                    if let Some(m) = hotspot_manager() {
                        let r = if on { m.StartTetheringAsync() } else { m.StopTetheringAsync() };
                        let _ = r.and_then(|a| a.join());
                    }
                    later(&own, 1000, Cmd::Refresh);
                }
                _ => {}
            }
            net.hotspot = hotspot_on();
            status(&mut net);
            let on = |k| radio(k).map(|r| r.State().is_ok_and(|s| s == RadioState::On));
            (net.wifi, net.bluetooth) = (on(RadioKind::WiFi), on(RadioKind::Bluetooth));
            if scan {
                if let Some(w) = Wlan::open() {
                    unsafe { WlanScan(w.handle, &w.interface, None, None, None) };
                    match w.list() {
                        Ok(l) => (net.networks, net.blocked) = (l, false),
                        Err(e) => net.blocked = e == ERROR_ACCESS_DENIED.0,
                    }
                }
                net.devices = if net.bluetooth == Some(true) { devices() } else { vec![] };
            }
            if last.as_ref() != Some(&net) {
                last = Some(net.clone());
                post(net.clone());
            }
            cmd = match rx.recv() {
                Ok(c) => c,
                Err(_) => break,
            };
        }
    });
    tx
}
fn later(tx: &Sender<Cmd>, ms: u64, c: Cmd) {
    let tx = tx.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        let _ = tx.send(c);
    });
}
