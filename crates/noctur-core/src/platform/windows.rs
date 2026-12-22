//! Parts only Windows needs: the scheduled tasks that start the app as administrator, the firewall, and
//! the start as administrator from within the app. The commands are built from text here, so this file
//! compiles and is tested on every system.

use std::path::PathBuf;

use super::elevate::{declined_is_cancelled, is_administrator, powershell, powershell_string};
use super::relaunch::after_this_process;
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

/// The PowerShell command that starts the app as administrator. The new copy gets only the number of this
/// process, to wait for its exit (`platform::relaunch`): PowerShell joins the arguments with spaces, so the text of a link or a
/// path would arrive in pieces, some of them read as switches. The command fails when the user declines.
fn elevated_start(app: &str, argument: &str) -> String {
    let argument = powershell_string(argument);
    declined_is_cancelled(&format!(
        "Start-Process -FilePath {} -ArgumentList {argument} -Verb RunAs -ErrorAction Stop",
        powershell_string(app)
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

impl Tasks<'_> {
    /// Where the tasks' descriptions and the file of the app's arguments are written: the data folder.
    fn task_folder(&self) -> Result<PathBuf, Error> {
        let folder = self.locations.tasks.clone();
        std::fs::create_dir_all(&folder)?;
        Ok(folder)
    }

    /// The scheduled task that opens the app as administrator.
    fn run_task(&self) -> String {
        format!("{}-run", self.locations.name)
    }

    pub fn launcher(&self) -> PathBuf {
        self.locations.executable.with_file_name(LAUNCHER)
    }

    fn argument_file(&self) -> Result<PathBuf, Error> {
        Ok(self.task_folder()?.join("param.txt"))
    }

    /// Writes a task's description for `schtasks`, which reads UTF-16.
    pub(super) fn write_task(&self, name: &str, trigger: Trigger) -> Result<PathBuf, Error> {
        let app = &self.locations.executable;
        let arguments = self.argument_file()?;
        let xml = task_xml(
            &self.launcher().to_string_lossy(),
            &app.to_string_lossy(),
            &arguments.to_string_lossy(),
            trigger,
        );
        let bytes: Vec<u8> = format!("\u{feff}{xml}").encode_utf16().flat_map(u16::to_le_bytes).collect();
        let file = self.task_folder()?.join(format!("{name}.xml"));
        std::fs::write(&file, bytes)?;
        Ok(file)
    }

    /// Creates the task that opens the app as administrator without asking, or makes it new. Works only as
    /// administrator.
    pub async fn create_run_task(&self) -> Result<(), Error> {
        let name = self.run_task();
        let file = self.write_task(&name, Trigger::Never)?;
        let args = ["/create", "/tn", &name, "/xml", &file.to_string_lossy(), "/f"];
        self.runner.read(Command::new("schtasks.exe", args)).await?;
        Ok(())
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
        self.create_run_task().await?;
        let name = &self.locations.name;
        if at_login || self.runner.read(Command::new("schtasks.exe", ["/query", "/tn", name])).await.is_ok() {
            let file = self.write_task(name, Trigger::Login)?;
            let args = ["/create", "/tn", name, "/xml", &file.to_string_lossy(), "/f"];
            self.runner.read(Command::new("schtasks.exe", args)).await?;
        }
        Ok(())
    }

    /// Opens the app as administrator through the task, when this copy has no such rights. The launcher
    /// passes the arguments on from a file, one a line; the new copy waits for this one to exit. The
    /// caller exits after an Ok.
    pub async fn open_through_run_task(&self, args: &[String]) -> Result<(), Error> {
        let lines: Vec<String> = std::iter::once(after_this_process()).chain(args.iter().cloned()).collect();
        std::fs::write(self.argument_file()?, lines.join("\n"))?;
        self.runner.read(Command::new("schtasks.exe", ["/run", "/tn", &self.run_task()])).await?;
        Ok(())
    }

    /// "Restart as administrator". The system asks the user; after an Ok the caller quits and the new copy
    /// waits for that. Declining leaves this copy running and gives `Error::Declined`.
    pub async fn open_as_administrator(&self) -> Result<(), Error> {
        let app = self.locations.executable.to_string_lossy().into_owned();
        powershell(self.runner, &elevated_start(&app, &after_this_process())).await
    }

    /// Before the library opens: a copy without administrator rights opens one that has them, through the
    /// task, or else after the system's question. True when it did, and the caller exits; false to go on,
    /// with the rights or after the user declined.
    pub async fn start_as_administrator(&self, args: &[String]) -> bool {
        if is_administrator(self.runner).await {
            return false;
        }
        if self.has_run_task().await && self.open_through_run_task(args).await.is_ok() {
            return true;
        }
        self.open_as_administrator().await.is_ok()
    }
}

impl Noctur {
    pub fn tasks(&self) -> Tasks<'_> {
        Tasks { locations: self.paths.locations(), runner: &*self.runner }
    }

    #[cfg_attr(target_os = "linux", expect(dead_code))]
    pub(super) fn write_task(&self, name: &str, trigger: Trigger) -> Result<PathBuf, Error> {
        self.tasks().write_task(name, trigger)
    }

    /// "Restart as administrator", from the window.
    pub async fn open_as_administrator(&self) -> Result<(), Error> {
        self.tasks().open_as_administrator().await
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
        let file = tasks.write_task("noctur-run", Trigger::Never).unwrap();
        let words: Vec<u16> = std::fs::read(&file)
            .unwrap()
            .chunks(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        let xml = String::from_utf16(&words).unwrap();
        let _ = std::fs::remove_dir_all(&data);
        assert!(xml.contains("<Command>\"C:/Program Files/Noctur/noctur-run.exe\"</Command>"), "{xml}");
        assert!(xml.contains("param.txt\"</Arguments>"), "{xml}");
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

    // Guards against a path that breaks the task's description, and against a link or path of the old copy
    // reaching the one that runs as administrator.
    #[test]
    fn commands_hold_only_what_they_should() {
        let xml = task_xml(r"C:\Users\A & B\noctur-run.exe", r"C:\Noctur.exe", r"C:\p.txt", Trigger::Login);
        assert!(xml.contains(r#"<Command>"C:\Users\A &amp; B\noctur-run.exe"</Command>"#), "{xml}");
        assert!(xml.contains("<LogonTrigger>"));
        let script = elevated_start(r"C:\It's\Noctur.exe", "--noctur-after-pid=42");
        let start = r"Start-Process -FilePath 'C:\It''s\Noctur.exe' -ArgumentList '--noctur-after-pid=42' -Verb RunAs -ErrorAction Stop";
        assert!(script.starts_with(&format!("try {{ {start} }} catch")), "{script}");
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
