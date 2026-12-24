//! Parts only Windows needs: the scheduled tasks that start the app as administrator, the firewall, and
//! the start as administrator from within the app. The commands are built from text here, so this file
//! compiles and is tested on every system.

use std::path::PathBuf;

use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};

use super::elevate::{declined_is_cancelled, is_administrator, powershell, powershell_string};
use super::relaunch::after_this_process;
use crate::deep_link::DeepLink;
use crate::error::Error;
use crate::noctur::Noctur;
use crate::paths::Locations;
use crate::run::{Command, Runner};

/// When a task runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Trigger {
    Login,
    /// Only when the app asks for it.
    Never,
}

fn xml_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn task_xml(launcher: &str, app: &str, arguments: &str, trigger: Trigger) -> String {
    let triggers = match trigger {
        Trigger::Never => "<Triggers />",
        Trigger::Login => {
            "<Triggers><LogonTrigger><Enabled>true</Enabled><Delay>PT3S</Delay></LogonTrigger></Triggers>"
        }
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  {triggers}
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>false</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>3</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>"{}"</Command>
      <Arguments>"{}" "{}"</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        xml_text(launcher),
        xml_text(app),
        xml_text(arguments)
    )
}

/// The PowerShell command that starts the app as administrator. The new copy gets the number of this process,
/// to wait for its exit (`platform::relaunch`), and the link this one was opened with, as through the task;
/// nothing else. The command fails when the user declines.
fn elevated_start(app: &str, after: &str, link: Option<&str>) -> String {
    // PowerShell joins the arguments with spaces, so a link with a space or a quote would arrive in pieces, some of
    // them read as switches, and it takes the curly quotes for its own. A link means the same with these encoded.
    const APART: &AsciiSet = &CONTROLS.add(b' ').add(b'"').add(b'\'');
    let link = link.map(|link| format!(" {}", utf8_percent_encode(link, APART))).unwrap_or_default();
    declined_is_cancelled(&format!(
        "Start-Process -FilePath {} -ArgumentList {} -Verb RunAs -ErrorAction Stop",
        powershell_string(app),
        powershell_string(&format!("{after}{link}"))
    ))
}

/// The scheduled tasks and the start as administrator, for the app at `locations`. The app uses it at start,
/// before the library opens; the library through `Noctur::tasks`.
pub struct Tasks<'a> {
    pub locations: &'a Locations,
    pub runner: &'a dyn Runner,
}

/// The launcher, beside the app's program: in the install folder, which only administrators can write to,
/// so no program of the user can put another one in its place for the task to run.
pub const LAUNCHER: &str = "noctur-run.exe";

/// The arguments with which the app makes its tasks and ends, as administrator; the second one adds the task
/// that starts it at login. The installer passes them too.
pub const RENEW_WITH_LOGIN: [&str; 2] = ["--renew-tasks", "--start-at-login"];

impl Tasks<'_> {
    /// The scheduled task that opens the app as administrator.
    fn run_task(&self) -> String {
        format!("{}-run", self.locations.name)
    }

    pub fn launcher(&self) -> PathBuf {
        self.locations.executable.with_file_name(LAUNCHER)
    }

    /// The file of the app's arguments, in the data folder, as a copy without administrator rights writes it.
    /// The launcher passes on only what needs none (`crates/noctur-run`).
    fn argument_file(&self) -> Result<PathBuf, Error> {
        std::fs::create_dir_all(&self.locations.tasks)?;
        // Another name than 1.5's, whose launcher would pass on every line of it.
        Ok(self.locations.tasks.join("arguments.txt"))
    }

    /// Creates a task, or makes it new. Works only as administrator. `schtasks` reads the description from a
    /// file, in UTF-16; it lies in the install folder, where no program of the user can change what is to run
    /// as administrator. Its name is this process's own: the installer and the app can make the same task at once.
    async fn create_task(&self, name: &str, trigger: Trigger) -> Result<(), Error> {
        let file = self.locations.executable.with_file_name(format!("{name}-{}.xml", std::process::id()));
        std::fs::write(&file, self.describe(trigger)?)?;
        let args = ["/create", "/tn", name, "/xml", &file.to_string_lossy(), "/f"];
        let created = self.runner.read(Command::new("schtasks.exe", args)).await;
        let _ = std::fs::remove_file(&file);
        created?;
        Ok(())
    }

    fn describe(&self, trigger: Trigger) -> Result<Vec<u8>, Error> {
        let app = &self.locations.executable;
        let arguments = self.argument_file()?;
        let xml = task_xml(
            &self.launcher().to_string_lossy(),
            &app.to_string_lossy(),
            &arguments.to_string_lossy(),
            trigger,
        );
        Ok(format!("\u{feff}{xml}").encode_utf16().flat_map(u16::to_le_bytes).collect())
    }

    pub async fn has_run_task(&self) -> bool {
        self.runner.read(Command::new("schtasks.exe", ["/query", "/tn", &self.run_task()])).await.is_ok()
    }

    pub async fn delete_run_task(&self) -> Result<(), Error> {
        self.runner.read(Command::new("schtasks.exe", ["/delete", "/tn", &self.run_task(), "/f"])).await?;
        Ok(())
    }

    /// At a start with administrator rights: both tasks run this install's launcher with this app, also
    /// when an earlier version (1.5, which kept its launcher in the data folder) made them.
    /// With `at_login`, the task that starts the app at login is made even when there is none: the
    /// installer asks for it when 1.5, whose uninstaller deletes its tasks, started at login.
    pub async fn renew(&self, at_login: bool) -> Result<(), Error> {
        self.create_task(&self.run_task(), Trigger::Never).await?;
        let name = &self.locations.name;
        if at_login || self.runner.read(Command::new("schtasks.exe", ["/query", "/tn", name])).await.is_ok() {
            self.create_task(name, Trigger::Login).await?;
        }
        Ok(())
    }

    /// Opens the app as administrator through the task, when this copy has no such rights. The launcher
    /// passes the arguments on from a file, one a line; the new copy waits for this one to exit. The
    /// caller exits after an Ok.
    pub async fn open_through_run_task(&self, args: &[String]) -> Result<(), Error> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        // The launcher takes them for a minute only (`crates/noctur-run`).
        let asked = format!("--noctur-asked={}", now.as_secs());
        let lines: Vec<String> =
            [asked, after_this_process()].into_iter().chain(args.iter().cloned()).collect();
        std::fs::write(self.argument_file()?, lines.join("\n"))?;
        self.runner.read(Command::new("schtasks.exe", ["/run", "/tn", &self.run_task()])).await?;
        Ok(())
    }

    /// "Restart as administrator". The system asks the user; after an Ok the caller quits and the new copy
    /// waits for that. Declining leaves this copy running and gives `Error::Declined`.
    pub async fn open_as_administrator(&self, link: Option<&str>) -> Result<(), Error> {
        let app = self.locations.executable.to_string_lossy().into_owned();
        powershell(self.runner, &elevated_start(&app, &after_this_process(), link)).await
    }

    /// Before the library opens: a copy without administrator rights opens one that has them, through the
    /// task, or else after the system's question. True when it did, and the caller exits; false to go on,
    /// with the rights or after the user declined. `opened_by_a_copy` says that another copy opened this one
    /// for that already: it goes on with what it has, since trying again would never end.
    pub async fn start_as_administrator(&self, args: &[String], opened_by_a_copy: bool) -> bool {
        if opened_by_a_copy || is_administrator() {
            return false;
        }
        if self.has_run_task().await && self.open_through_run_task(args).await.is_ok() {
            return true;
        }
        self.open_as_administrator(DeepLink::among(args.iter().cloned()).as_deref()).await.is_ok()
    }
}

impl Noctur {
    pub fn tasks(&self) -> Tasks<'_> {
        Tasks { locations: self.paths.locations(), runner: &*self.runner }
    }

    /// "Restart as administrator", from the window.
    pub async fn open_as_administrator(&self) -> Result<(), Error> {
        self.tasks().open_as_administrator(None).await
    }

    /// Lets the app and its cores through the firewall: the built-in core and every downloaded one, so a
    /// core downloaded later works too once this is run again. The rules are Noctur's own group, replaced
    /// as a whole; 1.5's rules of the same names go. A rule that cannot be made is reported.
    pub async fn set_up_firewall(&self) -> Result<(), Error> {
        let programs = firewall_programs(self.paths.locations(), self.paths.built_in_core());
        self.powershell(&firewall_script(&programs)).await
    }

    /// Opens the tool that lets Store apps reach the proxy on this computer.
    pub async fn open_loopback_tool(&self) -> Result<(), Error> {
        let tool = self.paths.bundled_files().join("enableLoopback.exe");
        self.runner.read(Command::new(tool, [""; 0]).limit(None)).await?;
        Ok(())
    }
}

/// The group the firewall rules belong to, and 1.5's rule names, removed with them.
const FIREWALL_GROUP: &str = "Noctur";
const OLD_RULES: [&str; 3] = ["noctur", "noctur mihomo", "noctur mihomo-alpha"];

/// The app, the built-in core and every downloaded core.
fn firewall_programs(locations: &Locations, built_in: PathBuf) -> Vec<(&'static str, PathBuf)> {
    let mut programs = vec![("Noctur", locations.executable.clone()), ("Noctur mihomo", built_in)];
    if let Ok(entries) = std::fs::read_dir(&locations.downloaded_cores) {
        let mut cores: Vec<PathBuf> =
            entries.flatten().map(|entry| entry.path()).filter(|p| p.is_file()).collect();
        cores.sort();
        programs.extend(cores.into_iter().map(|core| ("Noctur mihomo", core)));
    }
    programs
}

fn firewall_script(programs: &[(&str, PathBuf)]) -> String {
    let old: Vec<String> = OLD_RULES.iter().map(|name| powershell_string(name)).collect();
    let mut script = format!(
        "Remove-NetFirewallRule -Group {} -ErrorAction SilentlyContinue\n\
         Remove-NetFirewallRule -DisplayName {} -ErrorAction SilentlyContinue\n",
        powershell_string(FIREWALL_GROUP),
        old.join(",")
    );
    for (name, program) in programs {
        script += &format!(
            "New-NetFirewallRule -DisplayName {} -Group {} -Direction Inbound -Action Allow -Program {} \
             -Enabled True -Profile Any -ErrorAction Stop | Out-Null\n",
            powershell_string(name),
            powershell_string(FIREWALL_GROUP),
            powershell_string(&program.to_string_lossy())
        );
    }
    script
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::elevate::elevated_run;

    // Guards against a task that runs as administrator a launcher from the data folder, which any program of
    // the user can replace: it runs the one beside the app, in the install folder.
    #[test]
    fn the_task_runs_the_launcher_beside_the_app() {
        let data = std::env::temp_dir().join(format!("noctur-tasks-{}", std::process::id()));
        let locations = Locations {
            name: "noctur".into(),
            data: data.clone(),
            resources: PathBuf::from(r"C:\Program Files\Noctur\resources"),
            downloaded_cores: PathBuf::from(r"C:\Program Files\Noctur\cores"),
            executable: PathBuf::from("C:/Program Files/Noctur/Noctur.exe"),
            temporary: std::env::temp_dir(),
            tasks: data.join("tasks"),
        };
        let tasks = Tasks { locations: &locations, runner: &crate::run::SystemRunner };
        let words: Vec<u16> = tasks
            .describe(Trigger::Never)
            .unwrap()
            .chunks(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        let xml = String::from_utf16(&words).unwrap();
        let _ = std::fs::remove_dir_all(&data);
        assert!(xml.contains("<Command>\"C:/Program Files/Noctur/noctur-run.exe\"</Command>"), "{xml}");
        assert!(xml.contains("arguments.txt\"</Arguments>"), "{xml}");
    }

    // Guards against a downloaded core that the firewall blocks, and against a rule that fails without a word.
    #[test]
    fn the_firewall_lets_every_core_through_and_reports_a_failure() {
        let folder = std::env::temp_dir().join(format!("noctur-firewall-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("cores")).unwrap();
        std::fs::write(folder.join("cores/mihomo-v1.19.36"), "").unwrap();
        let locations = Locations {
            name: "noctur".into(),
            data: folder.clone(),
            resources: folder.join("resources"),
            downloaded_cores: folder.join("cores"),
            executable: folder.join("Noctur.exe"),
            temporary: std::env::temp_dir(),
            tasks: folder.join("tasks"),
        };
        let script =
            firewall_script(&firewall_programs(&locations, folder.join("resources/sidecar/mihomo.exe")));
        let _ = std::fs::remove_dir_all(&folder);
        let core = folder.join("cores/mihomo-v1.19.36");
        assert!(script.contains(&format!("-Program '{}'", core.display())), "{script}");
        assert_eq!(script.matches("New-NetFirewallRule").count(), 3);
        assert!(
            script
                .lines()
                .filter(|line| line.starts_with("New-"))
                .all(|line| line.contains("-ErrorAction Stop"))
        );
        assert!(!script.contains("$ErrorActionPreference"), "{script}");
    }

    // Guards against a path that breaks the task's description, and against a link that is lost when there is no
    // task, or gives the copy that runs as administrator arguments of its own or PowerShell a command.
    #[test]
    fn commands_hold_only_what_they_should() {
        let xml = task_xml(r"C:\Users\A & B\noctur-run.exe", r"C:\Noctur.exe", r"C:\p.txt", Trigger::Login);
        assert!(xml.contains(r#"<Command>"C:\Users\A &amp; B\noctur-run.exe"</Command>"#), "{xml}");
        assert!(xml.contains("<LogonTrigger>"));
        let script = elevated_start(r"C:\It's\Noctur.exe", "--noctur-after-pid=42", None);
        let start = r"Start-Process -FilePath 'C:\It''s\Noctur.exe' -ArgumentList '--noctur-after-pid=42' -Verb RunAs -ErrorAction Stop";
        assert!(script.starts_with(&format!("try {{ {start} }} catch")), "{script}");
        assert!(
            elevated_start("C:\\O\u{2019}Brien\\Noctur.exe", "x", None)
                .contains("'C:\\O\u{2019}\u{2019}Brien\\")
        );
        let link =
            "noctur://install-config?url=https://a.example/s?t=1%2B2&name=A --renew-tasks\u{2019}; calc '\"";
        let script = elevated_start("Noctur.exe", "--noctur-after-pid=42", Some(link));
        let passed = "'--noctur-after-pid=42 noctur://install-config?url=https://a.example/s?t=1%2B2&name=A%20--renew-tasks%E2%80%99;%20calc%20%27%22'";
        assert!(script.contains(&format!("-ArgumentList {passed} -Verb")), "{script}");
    }

    // Guards against a path with spaces arriving in pieces: Start at Login failed for a user whose name
    // has a space, since the task's file lies in their own folder.
    #[test]
    fn an_elevated_program_gets_its_arguments_whole() {
        let script =
            elevated_run("schtasks.exe", &["/create", "/xml", r"C:\Users\A B\tasks\t.xml", r#"say "hi"\"#]);
        let line = r#"-ArgumentList '/create /xml "C:\Users\A B\tasks\t.xml" "say \"hi\"\\"'"#;
        assert!(script.contains(line), "{script}");
    }
}
