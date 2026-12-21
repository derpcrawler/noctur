//! Starting Noctur when the user logs in: a login item on macOS, a scheduled task on Windows. The task
//! starts the launcher `<name>-run.exe`, which opens the app with administrator rights.

use super::elevate::apple_string;
use super::windows::Trigger;
use crate::error::Error;
use crate::noctur::Noctur;
use crate::run::Command;

impl Noctur {
    pub async fn starts_at_login(&self) -> Result<bool, Error> {
        if cfg!(windows) {
            let name = &self.paths.locations().name;
            return Ok(self.runner.read(Command::new("schtasks.exe", ["/query", "/tn", name])).await.is_ok());
        }
        let names = self.system_events("get the name of every login item").await?;
        Ok(names.trim().split(", ").any(|name| name == self.bundle_name()))
    }

    pub async fn set_start_at_login(&self, on: bool) -> Result<(), Error> {
        if cfg!(windows) {
            let name = self.paths.locations().name.clone();
            return if on {
                let file = self.write_task(&name, Trigger::Login)?;
                let file = file.to_string_lossy();
                self.run_as_administrator("schtasks.exe", &["/create", "/tn", &name, "/xml", &file, "/f"])
                    .await
            } else {
                self.run_as_administrator("schtasks.exe", &["/delete", "/tn", &name, "/f"]).await
            };
        }
        if on == self.starts_at_login().await? {
            return Ok(());
        }
        let action = if on {
            let bundle = apple_string(&self.bundle_path());
            format!("make login item at end with properties {{path:{bundle}, hidden:false}}")
        } else {
            format!("delete login item {}", apple_string(&self.bundle_name()))
        };
        self.system_events(&action).await.map(drop)
    }

    async fn system_events(&self, action: &str) -> Result<String, Error> {
        let script = format!("tell application \"System Events\" to {action}");
        // The first time macOS asks the user whether Noctur may do this.
        let command = Command::new("/usr/bin/osascript", ["-e", &script]).limit(None);
        Ok(self.runner.read(command).await?)
    }

    /// "/Applications/Noctur.app" for the executable inside it.
    pub(crate) fn bundle_path(&self) -> String {
        let executable = self.paths.locations().executable.to_string_lossy().into_owned();
        match executable.split_once(".app/") {
            Some((bundle, _)) => format!("{bundle}.app"),
            None => executable,
        }
    }

    fn bundle_name(&self) -> String {
        let path = self.bundle_path();
        path.rsplit('/').next().unwrap_or(&path).trim_end_matches(".app").to_owned()
    }
}
