//! What Noctur asks macOS to do for the user, up to the command it runs.

use std::sync::{Arc, Mutex};

use noctur_core::{Error, Noctur};

use super::fake::Fake;
use super::mac::Mac;

async fn open(fake: &Fake, mac: &Arc<Mac>) -> Arc<Noctur> {
    let mut options = fake.options();
    options.runner = mac.clone();
    Noctur::open(options).await.unwrap()
}

// Guards against two login items for one app, one that another app's name hides, and one that cannot be
// removed.
#[tokio::test]
async fn one_login_item_is_kept() {
    let (fake, mac) = (Fake::new(), Mac::new(&[]));
    let noctur = open(&fake, &mac).await;
    let items = Arc::new(Mutex::new(vec!["Noctur Tools".to_owned()]));
    let list = items.clone();
    let bundle = format!("{}/Noctur.app", fake.path().display());
    mac.answer_scripts(move |script| {
        let mut items = list.lock().unwrap();
        if script.ends_with("get the name of every login item") {
            return Ok(format!("{}\n", items.join(", ")));
        }
        if script.contains("make login item") {
            assert!(script.contains(&format!("path:\"{bundle}\"")), "{script}");
            items.push("Noctur".into());
        } else {
            assert!(script.ends_with("delete login item \"Noctur\""), "{script}");
            items.retain(|name| name != "Noctur");
        }
        Ok(String::new())
    });
    assert_eq!(noctur.starts_at_login().await, Ok(false));
    noctur.set_start_at_login(true).await.unwrap();
    noctur.set_start_at_login(true).await.unwrap();
    assert_eq!(items.lock().unwrap()[..], ["Noctur Tools", "Noctur"]);
    assert_eq!(noctur.starts_at_login().await, Ok(true));
    noctur.set_start_at_login(false).await.unwrap();
    assert_eq!(items.lock().unwrap()[..], ["Noctur Tools"]);
}

// Guards against rights given to another file than the core in use, and a declined prompt shown as a
// failure.
#[tokio::test]
async fn tun_rights_go_to_the_core_in_use() {
    let (fake, mac) = (Fake::new(), Mac::new(&[]));
    let noctur = open(&fake, &mac).await;
    let core = fake.program().display().to_string();
    let scripts = Arc::new(Mutex::new(Vec::new()));
    let seen = scripts.clone();
    mac.answer_scripts(move |script| {
        seen.lock().unwrap().push(script.to_owned());
        Err("0:1: execution error: User canceled. (-128)".into())
    });
    assert!(!noctur.has_tun_rights().await);
    assert_eq!(noctur.grant_tun_rights().await, Err(Error::Declined));
    let script = scripts.lock().unwrap().join("");
    assert!(script.contains(&core) && script.ends_with("with administrator privileges"), "{script}");
}

// Guards against a core that goes on without the rights it was just given, so that TUN fails until the app
// starts again.
#[tokio::test]
async fn a_running_core_starts_again_with_its_new_rights() {
    let (fake, mac) = (Fake::new(), Mac::new(&[]));
    let noctur = open(&fake, &mac).await;
    mac.answer_scripts(|_| Ok(String::new()));
    noctur.start_core().await.unwrap().await.unwrap().unwrap();
    noctur.grant_tun_rights().await.unwrap();
    assert_eq!((fake.started().len(), fake.alive()), (2, 1));
}
