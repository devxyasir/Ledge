//! Wi-Fi network facts and rules, with no Windows code: security naming,
//! band and channel from frequency, profile XML, password rules, list
//! merging and the expanded-detail layout height. The platform crate feeds
//! raw WLAN values in; the shell draws what this decides.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Security {
    #[default]
    Unknown,
    Open,
    Wep,
    WpaPersonal,
    Wpa2Personal,
    Wpa3Personal,
    Enterprise,
}

impl Security {
    /// From DOT11_AUTH_ALGORITHM / DOT11_CIPHER_ALGORITHM values.
    pub fn from_auth_cipher(auth: i32, cipher: i32, secure: bool) -> Security {
        match auth {
            1 if !secure => Security::Open,         // 80211_OPEN, no security
            1 | 2 => Security::Wep,                 // open/shared key with WEP
            4 => Security::WpaPersonal,             // WPA_PSK
            7 => Security::Wpa2Personal,            // RSNA_PSK
            9 => Security::Wpa3Personal,            // WPA3_SAE
            3 | 6 | 8 | 11 => Security::Enterprise, // WPA / RSNA / WPA3 / WPA3_ENT
            10 => Security::Open,                   // OWE: encrypted but no password
            _ if !secure || cipher == 0 => Security::Open,
            _ => Security::Unknown,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Security::Open => "Open",
            Security::Wep => "WEP",
            Security::WpaPersonal => "WPA-Personal",
            Security::Wpa2Personal => "WPA2-Personal",
            Security::Wpa3Personal => "WPA3-Personal",
            Security::Enterprise => "WPA2/WPA3-Enterprise",
            Security::Unknown => "Secured",
        }
    }
    /// A password can be typed for these. Enterprise needs a sign-in
    /// Windows handles itself, so no password field is offered.
    pub fn takes_password(self) -> bool {
        matches!(self, Security::Wep | Security::WpaPersonal | Security::Wpa2Personal | Security::Wpa3Personal | Security::Unknown)
    }
    fn profile_auth(self) -> (&'static str, &'static str) {
        match self {
            Security::Wpa3Personal => ("WPA3SAE", "AES"),
            Security::WpaPersonal => ("WPAPSK", "TKIP"),
            Security::Wep => ("shared", "WEP"),
            _ => ("WPA2PSK", "AES"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Network {
    pub ssid: String,
    /// 0-100.
    pub signal: u32,
    pub secure: bool,
    pub known: bool,
    pub connected: bool,
    /// What Windows calls the saved profile; not always the SSID.
    pub profile: String,
    pub security: Security,
    /// "2.4 GHz" / "5 GHz" / "6 GHz", empty when unknown.
    pub band: String,
    pub channel: Option<u32>,
    /// Saved profile joins by itself.
    pub auto: bool,
    /// Local address, only for the connected network when known.
    pub ip: Option<String>,
}

impl Network {
    pub fn needs_password(&self) -> bool {
        self.secure && !self.known && !self.connected && self.security.takes_password()
    }
    pub fn can_forget(&self) -> bool {
        self.known && !self.profile.is_empty()
    }
}

/// One row per SSID: strongest signal wins, facts combine. Two different
/// networks can share a name, so secured wins over open.
pub fn merge(list: Vec<Network>) -> Vec<Network> {
    let mut out: Vec<Network> = vec![];
    for w in list {
        if w.ssid.is_empty() {
            continue;
        }
        match out.iter_mut().find(|o| o.ssid == w.ssid) {
            Some(o) => {
                if w.signal > o.signal {
                    o.signal = w.signal;
                    if !w.band.is_empty() {
                        o.band = w.band.clone();
                        o.channel = w.channel;
                    }
                }
                o.known |= w.known;
                o.secure |= w.secure;
                o.connected |= w.connected;
                o.auto |= w.auto;
                if o.profile.is_empty() {
                    o.profile = w.profile.clone();
                }
                if o.security == Security::Unknown || (o.security == Security::Open && w.secure) {
                    o.security = w.security;
                }
                if o.ip.is_none() {
                    o.ip = w.ip.clone();
                }
            }
            None => out.push(w),
        }
    }
    out.sort_by_key(|w| (!w.connected, !w.known, std::cmp::Reverse(w.signal)));
    out
}

/// Band and channel from a BSS centre frequency in kHz.
pub fn band_channel(freq_khz: u32) -> (String, Option<u32>) {
    let mhz = freq_khz / 1000;
    let channel = match mhz {
        2412..=2472 => Some((mhz - 2407) / 5),
        2484 => Some(14),
        5000..=5900 => Some((mhz - 5000) / 5),
        5955..=7115 => Some((mhz - 5950) / 5),
        _ => None,
    };
    let band = match mhz {
        2400..=2500 => "2.4 GHz",
        5000..=5925 => "5 GHz",
        5926..=7125 => "6 GHz",
        _ => "",
    };
    (band.into(), channel)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A Windows WLAN profile. The password goes only into this XML, handed
/// straight to WlanSetProfile; it is never logged or stored by Ledge.
pub fn profile_xml(ssid: &str, password: &str, auto: bool, security: Security) -> String {
    let mode = if auto && !password.is_empty() { "auto" } else { "manual" };
    let security = if password.is_empty() {
        "<authEncryption><authentication>open</authentication><encryption>none</encryption><useOneX>false</useOneX></authEncryption>".to_string()
    } else {
        let (auth, cipher) = security.profile_auth();
        format!("<authEncryption><authentication>{auth}</authentication><encryption>{cipher}</encryption><useOneX>false</useOneX></authEncryption><sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", esc(password))
    };
    let s = esc(ssid);
    format!("<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{s}</name><SSIDConfig><SSID><name>{s}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>{mode}</connectionMode><MSM><security>{security}</security></MSM></WLANProfile>")
}

/// Whether a saved profile XML joins by itself.
pub fn profile_auto(xml: &str) -> bool {
    xml.contains("<connectionMode>auto</connectionMode>")
}

/// The same profile XML with the join mode flipped, everything else kept.
pub fn with_auto(xml: &str, auto: bool) -> String {
    let (from, to) = if auto { ("manual", "auto") } else { ("auto", "manual") };
    xml.replacen(&format!("<connectionMode>{from}</connectionMode>"), &format!("<connectionMode>{to}</connectionMode>"), 1)
}

/// `Err` is a message key for the interface, never the password itself.
pub fn check_password(password: &str, security: Security) -> Result<(), &'static str> {
    let n = password.chars().count();
    match security {
        Security::Wep => {
            if [5, 10, 13, 26].contains(&n) {
                Ok(())
            } else {
                Err("WEP keys are 5 or 13 characters")
            }
        }
        _ if n < 8 => Err("The password is at least 8 characters"),
        _ if n > 63 => Err("The password is at most 63 characters"),
        _ => Ok(()),
    }
}

/// A clear message key for a WLAN error code.
pub fn error_key(code: u32) -> &'static str {
    match code {
        5 => "Windows did not allow it. Location access may be off",
        87 => "Windows refused these network details",
        1168 => "That network is no longer there",
        0 => "Could not connect. Check the password and try again",
        _ => "Could not connect. Try again, or use Network settings",
    }
}

/// Height of the expanded detail under a network row, in interface units.
/// The shell lays out exactly these bands, in this order.
pub fn detail_height(needs_password: bool, show_properties: bool, has_error: bool) -> f32 {
    let mut h = 34.0; // status line
    if needs_password {
        h += 46.0; // password field
    }
    h += 34.0; // connect automatically
    if show_properties {
        h += 5.0 * 24.0; // signal, band, channel, security, address
    }
    if has_error {
        h += 26.0;
    }
    h + 48.0 // buttons
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(ssid: &str, signal: u32) -> Network {
        Network { ssid: ssid.into(), signal, ..Default::default() }
    }

    #[test]
    fn security_names_follow_auth() {
        assert_eq!(Security::from_auth_cipher(7, 4, true), Security::Wpa2Personal);
        assert_eq!(Security::from_auth_cipher(9, 4, true), Security::Wpa3Personal);
        assert_eq!(Security::from_auth_cipher(1, 0, false), Security::Open);
        assert_eq!(Security::from_auth_cipher(1, 1, true), Security::Wep);
        assert_eq!(Security::from_auth_cipher(6, 4, true), Security::Enterprise);
        assert!(!Security::Enterprise.takes_password());
        assert!(Security::Wpa2Personal.takes_password());
    }

    #[test]
    fn band_and_channel_from_frequency() {
        assert_eq!(band_channel(2_437_000), ("2.4 GHz".into(), Some(6)));
        assert_eq!(band_channel(2_484_000).1, Some(14));
        assert_eq!(band_channel(5_180_000), ("5 GHz".into(), Some(36)));
        assert_eq!(band_channel(5_745_000), ("5 GHz".into(), Some(149)));
        assert_eq!(band_channel(6_105_000), ("6 GHz".into(), Some(31)));
        assert_eq!(band_channel(0), (String::new(), None));
    }

    #[test]
    fn merge_keeps_strongest_and_combines_facts() {
        let mut a = net("Home", 40);
        a.band = "2.4 GHz".into();
        let mut b = net("Home", 85);
        b.band = "5 GHz".into();
        b.channel = Some(36);
        b.known = true;
        b.secure = true;
        b.security = Security::Wpa2Personal;
        b.profile = "Home".into();
        let out = merge(vec![a, b, net("", 99), net("Cafe", 60)]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].ssid, "Home"); // known first
        assert_eq!((out[0].signal, out[0].band.as_str(), out[0].channel), (85, "5 GHz", Some(36)));
        assert!(out[0].known && out[0].secure && !out[0].needs_password());
    }

    #[test]
    fn profile_xml_escapes_and_honours_auto() {
        let p = profile_xml("a<b>&\"c", "p&<w12345", true, Security::Wpa2Personal);
        assert!(p.contains("<name>a&lt;b&gt;&amp;&quot;c</name>"));
        assert!(p.contains("<keyMaterial>p&amp;&lt;w12345</keyMaterial>"));
        assert!(p.contains(">auto<") && p.contains("WPA2PSK"));
        assert!(profile_auto(&p));
        assert!(!profile_auto(&with_auto(&p, false)));
        let open = profile_xml("Cafe", "", true, Security::Open);
        assert!(!open.contains("sharedKey") && open.contains(">manual<")); // open never auto-joins
        let wpa3 = profile_xml("Home", "password1", false, Security::Wpa3Personal);
        assert!(wpa3.contains("WPA3SAE") && wpa3.contains(">manual<"));
    }

    #[test]
    fn password_rules_and_errors() {
        assert!(check_password("short", Security::Wpa2Personal).is_err());
        assert!(check_password("longenough", Security::Wpa2Personal).is_ok());
        assert!(check_password("abcde", Security::Wep).is_ok());
        assert!(check_password("abcdef", Security::Wep).is_err());
        assert!(error_key(5).contains("Location"));
        assert!(error_key(0).contains("password"));
    }

    #[test]
    fn detail_height_grows_with_bands() {
        let plain = detail_height(false, false, false);
        assert!(detail_height(true, false, false) > plain);
        assert!(detail_height(false, true, false) > plain);
        assert!(detail_height(true, true, true) > detail_height(true, true, false));
    }
}
