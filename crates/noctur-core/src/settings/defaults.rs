//! The settings of a new install, and what a setting falls back to.

use crate::yaml::{Map, parse_map};

const APP: &str = "
core: mihomo
silentStart: false
appTheme: system
palette: eclipse
background: gradient
navIcons: true
useWindowFrame: false
proxyInTray: true
useCustomTrayMenu: false
maxLogDays: 7
proxyCols: auto
connectionDirection: asc
connectionOrderBy: time
connectionInterval: 500
proxyDisplayOrder: default
autoCheckUpdate: false
autoCloseConnection: true
controlDns: false
controlSniff: false
hosts: []
sysProxy: {enable: true, mode: manual}
proxyMode: false
disableLoopbackDetector: false
disableEmbedCA: false
disableSystemCA: false
disableNftables: false
safePaths: []
disableGPU: false
proxyDisplayLayout: double
groupDisplayLayout: double
autoLightweight: true
autoLightweightDelay: 300
autoLightweightMode: tray
mainSwitchMode: tun
useHotReloadProfile: true
";

const CORE: &str = "
external-controller: ''
external-ui: ''
external-ui-url: https://github.com/Zephyruso/zashboard/releases/latest/download/dist.zip
external-controller-cors:
  allow-origins: ['https://metacubex.github.io', 'https://board.zash.run.place']
  allow-private-network: false
secret: ''
mode: rule
mixed-port: 7897
socks-port: 0
port: 0
redir-port: 0
tproxy-port: 0
log-level: info
find-process-mode: always
interface-name: ''
bind-address: '*'
keep-alive-idle: 0
keep-alive-interval: 0
disable-keep-alive: false
global-client-fingerprint: ''
lan-allowed-ips: [0.0.0.0/0, '::/0']
lan-disallowed-ips: []
authentication: []
skip-auth-prefixes: [127.0.0.1/32]
tun:
  enable: false
  stack: mixed
  auto-route: true
  auto-redirect: false
  auto-detect-interface: true
  dns-hijack: ['any:53']
  route-exclude-address:
    - 0.0.0.0/8
    - 10.0.0.0/8
    - 100.64.0.0/10
    - 127.0.0.0/8
    - 169.254.0.0/16
    - 172.16.0.0/12
    - 192.0.0.0/24
    - 192.0.2.0/24
    - 192.88.99.0/24
    - 192.168.0.0/16
    - 198.51.100.0/24
    - 203.0.113.0/24
    - 224.0.0.0/3
    - '::/127'
    - 'fc00::/7'
    - 'fe80::/10'
    - 'ff00::/8'
  mtu: 1500
dns:
  enable: true
  ipv6: true
  respect-rules: false
  enhanced-mode: fake-ip
  fake-ip-range: 198.18.0.1/16
  fake-ip-filter: ['*', +.lan, +.local, time.*.com, ntp.*.com, +.market.xiaomi.com]
  use-hosts: false
  use-system-hosts: false
  default-nameserver: ['tls://1.1.1.1']
  nameserver: ['https://1.1.1.1/dns-query', 'https://8.8.8.8/dns-query']
  proxy-server-nameserver: []
  direct-nameserver: []
sniffer:
  enable: true
  parse-pure-ip: true
  force-dns-mapping: true
  override-destination: false
  sniff:
    HTTP: {ports: [80, 443], override-destination: false}
    TLS: {ports: [443]}
  skip-domain: [+.push.apple.com]
  skip-dst-address:
    - 91.105.192.0/23
    - 91.108.4.0/22
    - 91.108.8.0/21
    - 91.108.16.0/21
    - 91.108.56.0/22
    - 95.161.64.0/20
    - 149.154.160.0/20
    - 185.76.151.0/24
    - '2001:67c:4e8::/48'
    - '2001:b28:f23c::/47'
    - '2001:b28:f23f::/48'
    - '2a0a:f280:203::/48'
profile: {store-selected: true, store-fake-ip: true}
geo-auto-update: false
geo-update-interval: 24
geodata-mode: false
geox-url:
  geoip: https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/geoip-lite.dat
  geosite: https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/geosite.dat
  mmdb: https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/geoip.metadb
  asn: https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/GeoLite2-ASN.mmdb
";

pub fn app() -> Map {
    built_in(APP)
}

pub fn core() -> Map {
    let mut map = built_in(CORE);
    if cfg!(any(windows, target_os = "linux"))
        && let Some(tun) = map.map_mut("tun")
    {
        tun.set("device", "mihomo");
    }
    map
}

pub fn profile_list() -> Map {
    built_in("items: []")
}

/// What the core runs with when there is no subscription.
pub const EMPTY_PROFILE: &str = "proxies: []\nproxy-groups: []\nrules: []\n";

fn built_in(text: &str) -> Map {
    parse_map(text).expect("the built-in settings are valid YAML")
}
