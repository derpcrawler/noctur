//! A Mac's network settings in memory, behind the commands the library runs. Any command a test does not
//! expect fails it.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use noctur_core::platform::network::Interface;
use noctur_core::run::{Command, Output, RunError, Runner, Running, SystemRunner};

/// What one kind of proxy of a service is set to: on or off, server or address, port.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Setting(pub bool, pub String, pub String);

#[derive(Default)]
pub struct Mac {
    /// By service and kind ("webproxy", "securewebproxy", "socksfirewallproxy", "autoproxy").
    settings: Mutex<BTreeMap<(String, String), Setting>>,
    calls: Mutex<Vec<String>>,
    /// Time each change takes.
    pub pause_ms: AtomicU64,
    offline: AtomicBool,
    /// Services that refuse every change, and whether they have an address.
    refusing: Mutex<BTreeMap<String, bool>>,
    /// Programs that were started to go on by themselves.
    pub started: Mutex<Vec<String>>,
    /// Answers `osascript`. It gets the AppleScript; Err is what osascript prints when it fails.
    script: Mutex<Option<Script>>,
}

type Script = Box<dyn Fn(&str) -> Result<String, String> + Send>;

const KINDS: [&str; 4] = ["webproxy", "securewebproxy", "socksfirewallproxy", "autoproxy"];

impl Mac {
    /// A Mac with these network services.
    pub fn new(services: &[&str]) -> Arc<Self> {
        let mac = Mac::default();
        for service in services {
            for kind in KINDS {
                mac.settings.lock().unwrap().insert((service.to_string(), kind.into()), Setting::default());
            }
        }
        Arc::new(mac)
    }

    pub fn answer_scripts(&self, answer: impl Fn(&str) -> Result<String, String> + Send + 'static) {
        *self.script.lock().unwrap() = Some(Box::new(answer));
    }

    /// Has a service refuse every change from now on.
    pub fn refuse(&self, service: &str, has_address: bool) {
        self.refusing.lock().unwrap().insert(service.into(), has_address);
    }

    pub fn set(&self, service: &str, kind: &str, setting: Setting) {
        self.settings.lock().unwrap().insert((service.into(), kind.into()), setting);
    }

    /// The settings that are on, as "service kind server:port".
    pub fn on(&self) -> Vec<String> {
        let settings = self.settings.lock().unwrap();
        let on = settings.iter().filter(|(_, setting)| setting.0);
        on.map(|((service, kind), Setting(_, server, port))| format!("{service} {kind} {server}:{port}"))
            .collect()
    }

    /// The commands that changed something, as their arguments.
    pub fn changes(&self) -> Vec<String> {
        self.calls.lock().unwrap().iter().filter(|call| call.starts_with("-set")).cloned().collect()
    }

    pub fn go_offline(&self, offline: bool) {
        self.offline.store(offline, Ordering::SeqCst);
    }

    pub fn interfaces(&self) -> Vec<Interface> {
        let mut all = vec![Interface { name: "utun3".into(), address: "198.18.0.1".parse().unwrap() }];
        if !self.offline.load(Ordering::SeqCst) {
            all.push(Interface { name: "en0".into(), address: "10.0.0.2".parse().unwrap() });
        }
        all
    }

    fn networksetup(&self, args: &[String]) -> String {
        let (verb, rest) = args.split_first().unwrap();
        if verb == "-listallnetworkservices" {
            let mut names: Vec<String> =
                self.settings.lock().unwrap().keys().map(|(s, _)| s.clone()).collect();
            names.dedup();
            return format!(
                "An asterisk (*) denotes that a network service is disabled.\n*Old VPN\n{}\n",
                names.join("\n")
            );
        }
        let mut settings = self.settings.lock().unwrap();
        let service = rest[0].clone();
        if verb == "-getinfo" {
            let has_address = self.refusing.lock().unwrap().get(&service) != Some(&false);
            let address = if has_address { "IP address: 10.0.0.2\n" } else { "" };
            return format!("DHCP Configuration\n{address}IPv6: Automatic\nIPv6 IP address: none\n");
        }
        if verb == "-setproxybypassdomains" {
            assert!(rest.len() > 1);
            return String::new();
        }
        let name = verb.trim_start_matches("-get").trim_start_matches("-set");
        let kind = name.trim_end_matches("state").trim_end_matches("url");
        let setting = settings.get_mut(&(service, kind.to_owned())).unwrap_or_else(|| panic!("{args:?}"));
        if verb.starts_with("-get") {
            let Setting(on, server, port) = setting;
            let on = if *on { "Yes" } else { "No" };
            return if kind == "autoproxy" {
                format!("URL: {server}\nEnabled: {on}\n")
            } else {
                format!("Enabled: {on}\nServer: {server}\nPort: {port}\nAuthenticated Proxy Enabled: 0\n")
            };
        }
        if name.ends_with("state") {
            setting.0 = rest[1] == "on";
        } else {
            *setting = Setting(true, rest[1].clone(), rest.get(2).cloned().unwrap_or_default());
        }
        String::new()
    }
}

impl Runner for Mac {
    fn start(&self, command: Command) -> Result<(), RunError> {
        let args: Vec<_> = command.args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
        let program = command.program.to_string_lossy();
        self.started.lock().unwrap().push(format!("{program} {}", args.join(" ")));
        Ok(())
    }

    fn run(&self, command: Command) -> Running<'_> {
        let args: Vec<String> = command.args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
        let program = command.program.to_string_lossy().into_owned();
        if command.program.to_string_lossy().starts_with("/tmp/n") {
            // A program of the test itself.
            return Box::pin(async move { SystemRunner.run(command).await });
        }
        Box::pin(async move {
            let stdout = match program.as_str() {
                "/usr/sbin/networksetup" => {
                    if args[0].starts_with("-set") {
                        tokio::time::sleep(Duration::from_millis(self.pause_ms.load(Ordering::SeqCst))).await;
                    }
                    if args[0].starts_with("-set") && self.refusing.lock().unwrap().contains_key(&args[1]) {
                        let stderr = "** Error: The parameters were not valid.\n".into();
                        return Ok(Output { code: Some(4), stderr, ..Default::default() });
                    }
                    self.calls.lock().unwrap().push(args.join(" "));
                    self.networksetup(&args)
                }
                "/usr/sbin/ioreg" => "\"IOPlatformUUID\" = \"00000000-1111-2222-3333-444444444444\"".into(),
                "/usr/sbin/sysctl" | "/usr/bin/sw_vers" => "x".into(),
                // The same tests on Linux: a desktop without a proxy.
                "gsettings" => if args[0] == "get" { "'none'\n" } else { "" }.into(),
                "/usr/bin/osascript" => {
                    let script = self.script.lock().unwrap();
                    let answer = script.as_ref().unwrap_or_else(|| panic!("unexpected script: {args:?}"));
                    match answer(&args[1]) {
                        Ok(text) => text,
                        Err(stderr) => return Ok(Output { code: Some(1), stderr, ..Default::default() }),
                    }
                }
                _ => panic!("unexpected command: {program} {args:?}"),
            };
            Ok(Output { code: Some(0), stdout, stderr: String::new() })
        })
    }
}
